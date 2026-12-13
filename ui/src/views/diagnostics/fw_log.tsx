// views/OPNsense/Diagnostics/fw_log.volt: Firewall: Log Files: Live View. The newest log
// entries (`firewall/log`, 10000 at first, then each second those after the newest digest),
// kept newest first up to the history size; shown, newest first up to the table size, are
// those passing the filters (every one, or with "or" any one) and the quick search. A filter
// is a field, an operator (contains and does not contain as a regular expression, is and is
// not as text, ignoring case) and a value; "address" and "port" filter on both sides. Filters
// are saved as templates (Diagnostics/Lvtemplate: `<field><operator><value>`, joined by
// commas). Hostnames are looked up (`dns/reverse_lookup`, 50 addresses a call) when asked;
// a record's details show in a dialog. The hash may name a first filter
// (`#field=..&operator=..&value=..`).
import ArrowBackIcon from "@mui/icons-material/ArrowBack";
import ArrowForwardIcon from "@mui/icons-material/ArrowForward";
import BlockIcon from "@mui/icons-material/Block";
import CloseIcon from "@mui/icons-material/Close";
import DeleteIcon from "@mui/icons-material/Delete";
import InfoIcon from "@mui/icons-material/InfoOutlined";
import KeyboardDoubleArrowRightIcon from "@mui/icons-material/KeyboardDoubleArrowRight";
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import RefreshIcon from "@mui/icons-material/Refresh";
import RestartAltIcon from "@mui/icons-material/RestartAlt";
import SaveIcon from "@mui/icons-material/Save";
import SearchIcon from "@mui/icons-material/Search";
import SwapHorizIcon from "@mui/icons-material/SwapHoriz";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Chip from "@mui/material/Chip";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControlLabel from "@mui/material/FormControlLabel";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import NativeSelect from "@mui/material/NativeSelect";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
  WRAP_HELP,
} from "../../table/stack";
import { ListTable } from "../../table/ListTable";
import { useEffect, useMemo, useRef, useState } from "react";
import { call } from "../../api";
import { decodeEntities } from "../../html";
import { useTranslations } from "../../i18n";
import { usePhone } from "../../phone";
import { peek } from "../../lastData";

const API = "/api/diagnostics/";
const SEED = 10000;

type LogRecord = Record<string, string | undefined>;

type Operator = "~" | "=" | "!~" | "!=";

interface Filter {
  field: string | string[];
  operator: Operator;
  value: string;
  /** What the chip shows for the value (an interface's name). */
  format?: string;
}

/** `$('<div>').text(text).html()`: the text as HTML would serialize it. */
function htmlText(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/\u00a0/g, "&nbsp;");
}

/** `_hashFilter()`: djb2 (xor) of field|operator|value, trimmed and lowercased. */
function hashFilter({ field, operator, value }: Filter): string {
  const text = [String(field), operator, value]
    .map((part) => part.trim().toLowerCase())
    .join("|");
  let hash = 5381;
  for (let at = 0; at < text.length; at++)
    hash = ((hash << 5) + hash) ^ text.charCodeAt(at);
  return (hash >>> 0).toString(16);
}

/** `_buildPredicate()`. */
function predicate(field: string, operator: Operator, value: string) {
  const needle = value.toLowerCase().trim();
  let regex: RegExp | null = null;
  if (operator === "~" || operator === "!~") {
    try {
      regex = new RegExp(needle, "i");
    } catch {
      regex = null;
    }
  }
  return (record: LogRecord) => {
    const haystack = record[field] ?? "";
    switch (operator) {
      case "~":
        return regex ? regex.test(haystack) : false;
      case "!~":
        return regex ? !regex.test(haystack) : true;
      case "=":
        return haystack.toLowerCase() === needle;
      case "!=":
        return haystack.toLowerCase() !== needle;
    }
  };
}

/** `_buildFilterFn()`: the filters (every one, or with OR any one), then the quick search
 * over every value. */
function passes(filters: Filter[], mode: "AND" | "OR", query: string) {
  const tests = filters.map((filter) => {
    if (!Array.isArray(filter.field))
      return predicate(filter.field, filter.operator, filter.value);
    const each = filter.field.map((field) =>
      predicate(field, filter.operator, filter.value),
    );
    // A negated filter on both sides must hold for each, any other for one.
    return filter.operator.includes("!")
      ? (record: LogRecord) => each.every((test) => test(record))
      : (record: LogRecord) => each.some((test) => test(record));
  });
  const wanted = query.toLowerCase().trim();
  return (record: LogRecord) => {
    if (tests.length === 0 && query === "") return true;
    if (tests.length > 0) {
      const ok =
        mode === "OR"
          ? tests.some((test) => test(record))
          : tests.every((test) => test(record));
      if (!ok) return false;
    }
    if (!wanted) return true;
    return Object.values(record).some((value) =>
      (value ?? "").toLowerCase().includes(wanted),
    );
  };
}

/** A filter's field as the stock page prints it: both sides joined by "or" ("and" when
 * negated), as its `toString()` is set. */
function fieldText(filter: Filter, t: (text: string) => string): string {
  if (!Array.isArray(filter.field)) return filter.field;
  return filter.field.join(
    filter.operator.includes("!") ? ` ${t("and")} ` : ` ${t("or")} `,
  );
}

/** `parseTemplate()`: a template's filters, as the stock page reads them back (`__port__`
 * falls through to `interface`, as its switch has no break there). */
function parseTemplate(
  filters: string,
  interfaces: Record<string, string>,
): Filter[] {
  return filters.split(",").map((text) => {
    const parts = text.split(/(!=|!~|=|~)/);
    const combined = /^\s*(\w+)\s+(or|and)\s+(\w+)\s*$/i.exec(parts[0] ?? "");
    let field: string | string[] = combined
      ? [combined[1] ?? "", combined[3] ?? ""]
      : (parts[0] ?? "");
    let format: string | undefined;
    switch (field) {
      case "__addr__":
        field = ["src", "dst"];
        break;
      case "__port__":
      case "interface":
      case "interface_name":
        format = interfaces[parts[2] ?? ""];
        field = "interface";
        break;
    }
    return {
      field,
      operator: (parts[1] ?? "~") as Operator,
      value: parts[2] ?? "",
      format,
    };
  });
}

/** `fetch_log()`: entries after `digest` (all, without), each with its status (0 pass,
 * 1 nat/rdr/binat, 2 block), its hostnames as known, and entities decoded. */
async function fetchLog(
  digest: string | null,
  limit: number | null,
  hostnames: Record<string, string>,
): Promise<LogRecord[] | undefined> {
  const found = await call<LogRecord[] | null>(
    "GET",
    logUrl(digest, limit),
  ).catch(() => null);
  return decodeLog(found, hostnames);
}

/** The log's URL: entries after `digest` (all, without), at most `limit`. */
const logUrl = (digest: string | null, limit: number | null) =>
  `${API}firewall/log/?digest=${encodeURIComponent(digest ?? "")}&limit=${limit === null ? "" : String(limit)}`;

/** The seed's last answer this session (the seed is the same URL each visit), decoded. */
const keptSeed = () =>
  decodeLog(peek<LogRecord[] | null>("GET", logUrl(null, SEED)), {});

/** The entries found, each with its status, hostnames and entities decoded. */
function decodeLog(
  found: LogRecord[] | null | undefined,
  hostnames: Record<string, string>,
): LogRecord[] | undefined {
  const status: Record<string, string> = {
    pass: "0",
    nat: "1",
    rdr: "1",
    binat: "1",
    block: "2",
  };
  if (!Array.isArray(found) || found.length === 0) return undefined;
  return found.map((record) => {
    const decoded: LogRecord = {};
    for (const [key, value] of Object.entries(record))
      decoded[key] =
        typeof value === "string" && value.includes("&")
          ? decodeEntities(value)
          : value;
    decoded.status = status[record.action ?? ""];
    decoded.srchostname = hostnames[record.src ?? ""];
    decoded.dsthostname = hostnames[record.dst ?? ""];
    return decoded;
  });
}

const STATUS_COLORS: Record<string, string> = {
  "0": "rgba(5, 142, 73, 0.3)",
  "1": "rgba(73, 173, 255, 0.3)",
  "2": "rgba(235, 9, 9, 0.3)",
};

const ICONS: Record<string, typeof BlockIcon> = {
  binat: SwapHorizIcon,
  block: BlockIcon,
  in: ArrowForwardIcon,
  nat: SwapHorizIcon,
  out: ArrowBackIcon,
  pass: PlayArrowIcon,
  rdr: SwapHorizIcon,
};

/** An address with its port, an IPv6 one's in brackets. */
function withPort(address: string, port: string | undefined, v6: boolean) {
  return port ? `${v6 ? `[${address}]` : address}:${port}` : address;
}

/** The "Detailed rule info" dialog: the record's fields in order, the rule linked, the
 * direction and action with their icons; search looks its hostnames up. */
function Details({
  record,
  hostnames,
  onLookedUp,
  onClose,
}: {
  record: LogRecord;
  hostnames: Record<string, string>;
  onLookedUp: (address: string, name: string) => void;
  onClose: () => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  const [names, setNames] = useState<Record<string, string>>({});
  const lookup = () => {
    for (const side of ["src", "dst"]) {
      const address = record[side] ?? "";
      const known = hostnames[address];
      if (known) {
        setNames((current) => ({ ...current, [side]: known }));
        continue;
      }
      call<Record<string, string> | null>(
        "GET",
        `${API}dns/reverse_lookup?address=${encodeURIComponent(address)}`,
      ).then(
        (found) => {
          const name = found?.[address];
          if (name === undefined) return;
          onLookedUp(address, name);
          setNames((current) => ({ ...current, [side]: name }));
        },
        () => undefined,
      );
    }
  };
  const keys = Object.keys(record)
    .filter((key) => !["__spec__", "__host__", "__digest__"].includes(key))
    .sort();
  return (
    <Dialog
      fullScreen={phone}
      open
      onClose={onClose}
      aria-labelledby="rule-info"
      maxWidth="md"
    >
      <DialogTitle id="rule-info">{t("Detailed rule info")}</DialogTitle>
      <DialogContent>
        <Table size="small" sx={STACKED_TABLE}>
          <TableBody sx={STACKED_BODY}>
            {keys.map((key) => {
              const value = record[key] ?? "";
              const Icon = ["dir", "action"].includes(key)
                ? ICONS[value]
                : undefined;
              let shown: React.ReactNode = value;
              if (key === "rid")
                shown =
                  value.length >= 32 ? (
                    <Link
                      target="_blank"
                      href={`/ui/diagnostics/firewall/rule_lookup?rid=${value}`}
                    >
                      {value}
                    </Link>
                  ) : null;
              else if (key === "srchostname" || key === "dsthostname")
                shown = names[key.replace("hostname", "")] ?? value;
              else if (Icon)
                shown = (
                  <>
                    <Icon fontSize="inherit" /> [{value}]
                  </>
                );
              return (
                <TableRow key={key} sx={STACKED_ROW}>
                  <TableCell sx={stackedLabel()}>{key}</TableCell>
                  <TableCell sx={[STACKED_CELL, WRAP_HELP]}>{shown}</TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      </DialogContent>
      <DialogActions>
        <IconButton aria-label={t("Lookup hostnames")} onClick={lookup}>
          <SearchIcon />
        </IconButton>
        <Button onClick={onClose}>{t("Close")}</Button>
      </DialogActions>
    </Dialog>
  );
}

interface Template {
  uuid: string;
  name: string;
  filters: string;
  or: string;
}

/** The saved templates (`lvtemplate/search_item`), none when that fails. */
function searchTemplates(): Promise<Template[]> {
  return call<{ rows?: Template[] }>(
    "GET",
    `${API}lvtemplate/search_item`,
  ).then(
    (found) => found.rows ?? [],
    () => [],
  );
}

export function DiagnosticsFwLog() {
  const t = useTranslations();
  const operators: [Operator, string][] = [
    ["~", t("contains")],
    ["=", t("is")],
    ["!~", t("does not contain")],
    ["!=", t("is not")],
  ];
  const operatorText = (operator: Operator) =>
    operators.find(([key]) => key === operator)?.[1] ?? operator;
  const fields: [string, string][] = [
    ["action", t("action")],
    ["interface", t("interface")],
    ["dir", t("dir")],
    ["__timestamp__", t("Time")],
    ["src", t("src")],
    ["srchostname", t("srchostname")],
    ["srcport", t("src_port")],
    ["dst", t("dst")],
    ["dsthostname", t("dsthostname")],
    ["dstport", t("dst_port")],
    ["__addr__", t("address")],
    ["__port__", t("port")],
    ["protoname", t("protoname")],
    ["label", t("label")],
    ["rid", t("rule id")],
    ["tcpflags", t("tcpflags")],
  ];

  // The last seed this session shows at once, marked as updating, until the fresh seed
  // replaces it; the polls start from the fresh one.
  const [kept] = useState(keptSeed);
  const [records, setRecords] = useState<LogRecord[]>(kept ?? []);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(kept !== undefined);
  const [interfaces, setInterfaces] = useState<Record<string, string>>();
  const [filters, setFilters] = useState<Filter[]>(() => {
    // GHSA-jc2q-xwmc-r3wh (26.7.11): the field keeps word characters only, the operator
    // and value are escaped as $('<div>').text(...).html() escapes them. (Without a field
    // the stock handler throws on null; either way no filter is added.)
    const params = new URLSearchParams(window.location.hash.slice(1));
    const field = (params.get("field") ?? "").replace(/\W/g, "");
    const operator = htmlText(params.get("operator") ?? "");
    const value = htmlText(params.get("value") ?? "");
    if (field && operator && value) {
      window.history.replaceState(null, "", window.location.pathname);
      return [{ field, operator: operator as Operator, value }];
    }
    return [];
  });
  const [mode, setMode] = useState<"AND" | "OR">("AND");
  const [query, setQuery] = useState("");
  const [typed, setTyped] = useState("");
  const [field, setField] = useState("action");
  const [operator, setOperator] = useState<Operator>("~");
  const [value, setValue] = useState("");
  const [picked, setPicked] = useState("");
  const [polling, setPolling] = useState(true);
  const [lookingUp, setLookingUp] = useState(false);
  const [tableSize, setTableSize] = useState(25);
  const [historySize, setHistorySize] = useState(SEED);
  const [details, setDetails] = useState<LogRecord>();
  const [templates, setTemplates] = useState<Template[]>([]);
  // Nothing picked at first: the picker shows its title, "Choose template".
  const [template, setTemplate] = useState("");
  const [staging, setStaging] = useState(false);
  const [naming, setNaming] = useState(false);
  const [templateName, setTemplateName] = useState("");
  const [failure, setFailure] = useState<string>();
  const [names, setNames] = useState<Record<string, string>>({});
  /** The addresses asked for (the lookups' own), and the names known (for the fetches). */
  const asked = useRef(new Set<string>());
  const namesRef = useRef(names);
  useEffect(() => {
    namesRef.current = names;
  }, [names]);

  /** Those after the newest digest (configd ends them with that one, left out), newest
   * first before those kept, up to the history size. Nothing while a seed is loading: the
   * rows shown are then a kept seed's, and entries after it would land on the fresh seed
   * twice. */
  const fetchNewer = (newest: string | undefined) => {
    if (newest === undefined || loading) return Promise.resolve();
    return fetchLog(newest, null, namesRef.current).then((found) => {
      if (!found || found[0]?.__digest__ === newest) return;
      setRecords((kept) =>
        [...found.slice(0, -1), ...kept].slice(0, historySize),
      );
    });
  };

  // The interface names, then the seed.
  useEffect(() => {
    call<Record<string, string>>(
      "GET",
      `${API}interface/get_interface_names`,
    ).then(
      (names) => {
        setInterfaces(names);
        void fetchLog(null, SEED, namesRef.current).then((found) => {
          setRecords(found ?? []);
          setLoading(false);
          setRefreshing(false);
        });
      },
      () => {
        setInterfaces({});
        // No seed follows: kept lines give way rather than wait for one.
        setRecords([]);
        setRefreshing(false);
      },
    );
  }, []);

  // Each second while auto-refresh is on, after the seed: the newest digest and the fetch
  // as they are at that moment.
  const newestRef = useRef<string | undefined>(undefined);
  const pollRef = useRef(fetchNewer);
  useEffect(() => {
    newestRef.current = records[0]?.__digest__;
    pollRef.current = fetchNewer;
  });
  useEffect(() => {
    if (!polling || loading) return;
    const timer = window.setInterval(
      () => void pollRef.current(newestRef.current),
      1000,
    );
    return () => window.clearInterval(timer);
  }, [polling, loading]);

  const loadTemplates = (selected?: string) =>
    searchTemplates().then((found) => {
      setTemplates(found);
      if (selected) setTemplate(selected);
    });
  useEffect(() => {
    void searchTemplates().then(setTemplates);
  }, []);

  // The quick search, after typing stops for 250ms.
  useEffect(() => {
    const timer = window.setTimeout(() => setQuery(typed), 250);
    return () => window.clearTimeout(timer);
  }, [typed]);

  const shown = useMemo(() => {
    const test = passes(filters, mode, query);
    const out: LogRecord[] = [];
    for (const record of records) {
      if (out.length >= tableSize) break;
      if (test(record)) out.push(record);
    }
    return out;
  }, [records, filters, mode, query, tableSize]);

  // Hostnames: the shown addresses not yet asked for, 50 a call.
  useEffect(() => {
    if (!lookingUp) return;
    const pending: string[] = [];
    for (const record of shown)
      for (const address of [record.src, record.dst])
        if (address && !asked.current.has(address)) {
          asked.current.add(address);
          pending.push(address);
        }
    for (let at = 0; at < pending.length; at += 50) {
      const batch = pending.slice(at, at + 50);
      const query = batch
        .map((address) => `address[]=${encodeURIComponent(address)}`)
        .join("&");
      call<Record<string, string> | null>(
        "GET",
        `${API}dns/reverse_lookup?${query}`,
      ).then(
        (found) =>
          setNames((current) => {
            const next = { ...current };
            for (const address of batch)
              next[address] = found?.[address] || address;
            return next;
          }),
        () => {
          for (const address of batch) asked.current.delete(address);
        },
      );
    }
  }, [lookingUp, shown]);

  const addFilter = (filter: Filter) =>
    setFilters((current) =>
      current.some((found) => hashFilter(found) === hashFilter(filter))
        ? current.map((found) =>
            hashFilter(found) === hashFilter(filter) ? filter : found,
          )
        : [...current, filter],
    );
  const apply = () => {
    const wanted = value.trim();
    if (!wanted && field !== "interface") return;
    if (field === "__addr__")
      addFilter({ field: ["src", "dst"], operator, value: wanted });
    else if (field === "__port__")
      addFilter({ field: ["srcport", "dstport"], operator, value: wanted });
    else if (field === "interface")
      addFilter({
        field,
        operator,
        value: picked,
        format: interfaces?.[picked],
      });
    else addFilter({ field, operator, value: wanted });
  };

  const serialized = () =>
    filters
      .map(
        (filter) => `${fieldText(filter, t)}${filter.operator}${filter.value}`,
      )
      .join(",");
  const saved = (answer: { result?: string; uuid?: string }, title: string) => {
    if (answer.result === "saved" || answer.result === "deleted") {
      setStaging(false);
      setNaming(false);
      setTemplateName("");
      void loadTemplates(answer.uuid);
    } else setFailure(`${title}: ${String(answer.result)}`);
  };
  const save = () => {
    const or = mode === "OR" ? 1 : 0;
    if (naming && templateName.length >= 1) {
      void call<{ result?: string; uuid?: string }>(
        "POST",
        `${API}lvtemplate/add_item/`,
        { template: { name: templateName, filters: serialized(), or } },
      ).then((answer) => saved(answer, t("Add filters template")));
    } else if (!naming) {
      const current = templates.find((found) => found.uuid === template);
      if (!current) return;
      void call<{ result?: string }>(
        "POST",
        `${API}lvtemplate/set_item/${current.uuid}`,
        { template: { name: current.name, or, filters: serialized() } },
      ).then((answer) => saved(answer, t("Filters template edit")));
    }
  };
  const remove = () => {
    if (template === "__none__" || template === "") return;
    void call<{ result?: string }>(
      "POST",
      `${API}lvtemplate/del_item/${template}`,
      {},
    ).then((answer) => {
      setTemplate("");
      saved(answer, t("Filters template delete"));
    });
  };
  const pick = (picked: string) => {
    setTemplate(picked);
    if (picked === "__new__") {
      setNaming(true);
      return;
    }
    if (picked === "__none__") {
      setFilters([]);
      setMode("AND");
      return;
    }
    const found = templates.find((item) => item.uuid === picked);
    if (!found) return;
    setFilters(parseTemplate(found.filters, interfaces ?? {}));
    setMode(found.or === "1" ? "OR" : "AND");
  };

  const address = (record: LogRecord, side: "src" | "dst") => {
    const v6 = record.ipversion === "6";
    if (!lookingUp)
      return withPort(record[side] ?? "", record[`${side}port`], v6);
    const name = names[record[side] ?? ""];
    if (!name)
      return <CircularProgress size={12} aria-label={t("Lookup hostnames")} />;
    return withPort(name, record[`${side}port`], name.includes(":"));
  };

  // The columns' headings, by column.
  const headings = {
    interface: t("Interface"),
    direction: "",
    time: t("Time"),
    protocol: t("Protocol"),
    source: lookingUp ? t("Source Hostname") : t("Source"),
    destination: lookingUp ? t("Destination Hostname") : t("Destination"),
    action: t("Action"),
    label: t("Label"),
    details: "",
  };

  return (
    <Stack spacing={2}>
      <Stack
        direction={{ xs: "column", md: "row" }}
        spacing={4}
        sx={{ alignItems: "flex-start" }}
      >
        <Stack spacing={1}>
          <Typography variant="caption">{t("Filters")}</Typography>
          <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
            <TextField
              size="small"
              placeholder={t("Quick search (all fields)…")}
              value={typed}
              onChange={(event) => setTyped(event.target.value)}
            />
            <IconButton
              title={t("Refresh")}
              aria-label={t("Refresh")}
              onClick={() => void fetchNewer(records[0]?.__digest__)}
            >
              <RefreshIcon />
            </IconButton>
            <IconButton
              title={t(
                "Reset all table dimension modifications and reload the page",
              )}
              aria-label={t(
                "Reset all table dimension modifications and reload the page",
              )}
              onClick={() => window.location.reload()}
            >
              <RestartAltIcon />
            </IconButton>
          </Stack>
          <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
            <NativeSelect
              value={field}
              onChange={(event) => setField(event.target.value)}
              inputProps={{ "aria-label": t("Filter field") }}
            >
              {fields.map(([key, label]) => (
                <option key={key} value={key}>
                  {label}
                </option>
              ))}
            </NativeSelect>
            <NativeSelect
              value={operator}
              onChange={(event) => setOperator(event.target.value as Operator)}
              inputProps={{ "aria-label": t("Filter operator") }}
            >
              {operators.map(([key, label]) => (
                <option key={key} value={key}>
                  {label}
                </option>
              ))}
            </NativeSelect>
            {field === "interface" ? (
              <NativeSelect
                value={picked}
                onChange={(event) => setPicked(event.target.value)}
                inputProps={{ "aria-label": t("Filter value") }}
              >
                {Object.entries(interfaces ?? {}).map(([key, name]) => (
                  <option key={key} value={key}>
                    {name}
                  </option>
                ))}
              </NativeSelect>
            ) : (
              <TextField
                size="small"
                placeholder="Search…"
                value={value}
                onChange={(event) => setValue(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") apply();
                }}
                slotProps={{ htmlInput: { "aria-label": t("Filter value") } }}
              />
            )}
            <Button onClick={apply}>{t("Apply")}</Button>
          </Stack>
          <Typography variant="caption">{t("Active filters")}:</Typography>
          <Stack
            direction="row"
            spacing={0.5}
            sx={{ flexWrap: "wrap", alignItems: "center" }}
          >
            {filters.map((filter, at) => (
              <Stack
                key={hashFilter(filter)}
                direction="row"
                spacing={0.5}
                sx={{ alignItems: "center" }}
              >
                {at > 0 && <Typography variant="caption">{mode}</Typography>}
                <Chip
                  size="small"
                  label={`${fieldText(filter, t)} ${operatorText(filter.operator)} “${filter.format ?? filter.value}”`}
                  onDelete={() =>
                    setFilters((current) =>
                      current.filter(
                        (found) => hashFilter(found) !== hashFilter(filter),
                      ),
                    )
                  }
                  deleteIcon={
                    <CloseIcon
                      aria-label="Remove filter"
                      titleAccess="Remove filter"
                      role="button"
                    />
                  }
                />
              </Stack>
            ))}
          </Stack>
        </Stack>
        <Stack spacing={1} sx={{ ml: { md: "auto" } }}>
          <Typography variant="caption">{t("Templates")}</Typography>
          <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
            {staging ? (
              <IconButton
                aria-label={t("Cancel")}
                onClick={() => {
                  setStaging(false);
                  setNaming(false);
                  setTemplate("");
                }}
              >
                <CloseIcon />
              </IconButton>
            ) : (
              <IconButton
                aria-label={t("New template")}
                onClick={() => {
                  setStaging(true);
                  setNaming(true);
                }}
              >
                <KeyboardDoubleArrowRightIcon />
              </IconButton>
            )}
            {naming ? (
              <TextField
                size="small"
                placeholder={t("Template name...")}
                value={templateName}
                onChange={(event) => setTemplateName(event.target.value)}
                slotProps={{
                  htmlInput: { "aria-label": t("Template name...") },
                }}
              />
            ) : (
              <NativeSelect
                value={template}
                onChange={(event) => pick(event.target.value)}
                inputProps={{ "aria-label": t("Choose template") }}
              >
                <option value="" disabled hidden>
                  {t("Choose template")}
                </option>
                <option value="__none__">{t("None")}</option>
                {templates.map((item) => (
                  <option key={item.uuid} value={item.uuid}>
                    {item.name}
                  </option>
                ))}
              </NativeSelect>
            )}
            {staging ? (
              <IconButton aria-label={t("Save template")} onClick={save}>
                <SaveIcon />
              </IconButton>
            ) : (
              <IconButton aria-label={t("Delete template")} onClick={remove}>
                <DeleteIcon />
              </IconButton>
            )}
          </Stack>
        </Stack>
        <Stack spacing={1}>
          <Typography variant="caption">{t("Options")}</Typography>
          <FormControlLabel
            control={
              <Checkbox
                checked={polling}
                onChange={(event) => setPolling(event.target.checked)}
              />
            }
            label={t("Auto-refresh")}
          />
          <FormControlLabel
            control={
              <Checkbox
                checked={lookingUp}
                onChange={(event) => setLookingUp(event.target.checked)}
              />
            }
            label={t("Lookup hostnames")}
          />
          <FormControlLabel
            control={
              <Checkbox
                checked={mode === "OR"}
                onChange={(event) =>
                  setMode(event.target.checked ? "OR" : "AND")
                }
              />
            }
            label={t("Select any of given criteria (or)")}
          />
          <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
            <NativeSelect
              value={tableSize}
              onChange={(event) => setTableSize(Number(event.target.value))}
              inputProps={{ "aria-label": t("Table size") }}
            >
              {[25, 50, 75, 100, 1000, 5000, 10000].map((size) => (
                <option key={size} value={size}>
                  {size}
                </option>
              ))}
            </NativeSelect>
            <Typography variant="body2">{t("Table size")}</Typography>
          </Stack>
          <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
            <NativeSelect
              value={historySize}
              onChange={(event) => {
                const size = Number(event.target.value);
                setHistorySize(size);
                setLoading(true);
                void fetchLog(null, size, namesRef.current).then((found) => {
                  setRecords(found ?? []);
                  setLoading(false);
                  setRefreshing(false);
                });
              }}
              inputProps={{ "aria-label": t("History size") }}
            >
              {[10000, 20000, 30000].map((size) => (
                <option key={size} value={size}>
                  {size}
                </option>
              ))}
            </NativeSelect>
            <Typography variant="body2">{t("History size")}</Typography>
          </Stack>
        </Stack>
      </Stack>
      <Box sx={{ position: "relative" }}>
        {refreshing ? (
          <LinearProgress
            aria-label={t("Updating")}
            sx={{ position: "absolute", top: 0, left: 0, right: 0, height: 2 }}
          />
        ) : (
          loading && <CircularProgress size={24} />
        )}
        <ListTable
          size="small"
          rows={shown}
          rowKey={(record) => record.__digest__ ?? ""}
          rowProps={(record) => ({
            sx: { bgcolor: STATUS_COLORS[record.status ?? ""] },
          })}
          open={setDetails}
          status={(record) =>
            record.action ? (
              <Chip
                size="small"
                label={record.action}
                sx={{ bgcolor: STATUS_COLORS[record.status ?? ""] }}
              />
            ) : undefined
          }
          commands={(record) => [
            {
              label: t("Detailed rule info"),
              run: () => setDetails(record),
            },
          ]}
          columns={[
            {
              id: "interface",
              header: headings.interface,
              cell: (record) =>
                interfaces?.[record.interface ?? ""] ?? record.interface,
            },
            {
              id: "direction",
              header: headings.direction,
              cell: (record) => (record.dir === "in" ? t("In") : t("Out")),
            },
            {
              id: "time",
              header: headings.time,
              card: "title",
              cell: (record) => record.__timestamp__,
            },
            {
              id: "protocol",
              header: headings.protocol,
              cell: (record) => (record.protoname ?? "").toUpperCase(),
            },
            {
              id: "source",
              header: headings.source,
              cell: (record) => address(record, "src"),
            },
            {
              id: "destination",
              header: headings.destination,
              cell: (record) => address(record, "dst"),
            },
            {
              id: "action",
              header: headings.action,
              card: "status",
              cell: (record) => record.action,
            },
            {
              id: "label",
              header: headings.label,
              cell: (record) => record.label,
            },
            {
              id: "details",
              header: headings.details,
              // The card's tap and Actions menu open the details.
              card: "hide",
              cell: (record) => (
                <IconButton
                  size="small"
                  aria-label={t("Detailed rule info")}
                  onClick={() => setDetails(record)}
                >
                  <InfoIcon fontSize="small" />
                </IconButton>
              ),
            },
          ]}
        />
      </Box>
      {details && (
        <Details
          record={details}
          hostnames={names}
          onLookedUp={(address, name) =>
            setNames((current) => ({ ...current, [address]: name }))
          }
          onClose={() => setDetails(undefined)}
        />
      )}
      <Dialog
        open={failure !== undefined}
        onClose={() => setFailure(undefined)}
      >
        <DialogContent>{failure}</DialogContent>
        <DialogActions>
          <Button onClick={() => setFailure(undefined)}>{t("Close")}</Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
