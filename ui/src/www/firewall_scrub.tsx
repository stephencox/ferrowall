// www/firewall_scrub.php and www/firewall_scrub_edit.php: Firewall: Settings: Normalization,
// over /ferrowall/www/. The list: the general settings and their Save, the apply box while
// the filter is dirty, and the rules with their toggle, move, edit, delete and clone, as the
// stock page posts its `act`. The editor: the rule's interfaces, direction and protocol, its
// source and destination (an alias, a network or an address with its mask) and ports (only
// for TCP and UDP, as the stock script enables them), and its normalizations (hidden for a
// no-scrub rule, whose fields are then not posted, as the stock form disables them).
import AddIcon from "@mui/icons-material/Add";
import ContentCopyIcon from "@mui/icons-material/ContentCopy";
import DeleteIcon from "@mui/icons-material/Delete";
import EditIcon from "@mui/icons-material/Edit";
import KeyboardDoubleArrowDownIcon from "@mui/icons-material/KeyboardDoubleArrowDown";
import ListIcon from "@mui/icons-material/List";
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import WestIcon from "@mui/icons-material/West";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import FormControl from "@mui/material/FormControl";
import FormHelperText from "@mui/material/FormHelperText";
import IconButton from "@mui/material/IconButton";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import {
  Fragment,
  useCallback,
  useEffect,
  useId,
  useState,
  type ChangeEvent,
} from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { navigate } from "../navigation";
import { FailedSteps } from "./FailedSteps";
import { InputErrors } from "./InputErrors";
import {
  bits,
  CheckRow,
  Row,
  Section,
  Select,
  text,
  ticked,
  type Form,
} from "./interfaces/common";
import { Confirm, PageLink } from "./links";
import { type ListColumn, ListTable } from "../table/ListTable";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
} from "../table/stack";

const LIST = "/ferrowall/www/firewall_scrub.php";
const EDIT = "/ferrowall/www/firewall_scrub_edit.php";
const LIST_PAGE = "/firewall_scrub.php";
const EDIT_PAGE = "/firewall_scrub_edit.php";

/** A source or destination as the list describes it. */
export interface Cell {
  not: boolean;
  value: string;
  kind: "alias" | "net" | "address";
  label?: string;
  title?: string;
}

interface Rule {
  id: number;
  disabled: boolean;
  interfaces: string;
  src: Cell;
  dst: Cell;
  descr: string;
}

interface ListData {
  scrubnodf: boolean;
  scrubrnid: boolean;
  scrub_interface_disable: boolean;
  savemsg: string | null;
  dirty: boolean;
  rules: Rule[];
}

export interface Answer {
  result: string;
  location?: string;
  input_errors?: string[];
  failed_steps?: string[];
}

/** An alias summary (`<strong>` description, `<br/>` between items) as a plain title. */
const plain = (summary: string) =>
  summary
    .replace(/<br\s*\/?>/g, "\n")
    .replace(/<[^>]+>/g, "")
    .trim();

/** A rule's source or destination cell, as the stock list shows it. */
export function NetworkCell({ cell }: { cell: Cell }) {
  const t = useTranslations();
  return (
    <>
      {cell.not ? "!" : ""}
      {cell.kind === "alias" ? (
        <>
          <span title={plain(cell.title ?? "")}>{cell.value} </span>
          <IconButton
            component={Link}
            href={`/ui/firewall/alias/index/${cell.value}`}
            size="small"
            aria-label={t("edit alias")}
            title={t("edit alias")}
          >
            <ListIcon fontSize="small" />
          </IconButton>
        </>
      ) : cell.kind === "net" ? (
        cell.label
      ) : (
        cell.value
      )}
    </>
  );
}

/** The apply box: the page's message, its lines split at the `<br />` it holds. */
export function ApplyBox({
  message,
  onApply,
}: {
  message: string;
  onApply: () => void;
}) {
  const t = useTranslations();
  const lines = t(message).split(/<br\s*\/?>/);
  return (
    <Alert
      severity="info"
      action={
        <Button variant="contained" size="small" onClick={onApply}>
          {t("Apply changes")}
        </Button>
      }
    >
      {lines.map((line, at) => (
        <Fragment key={line}>
          {at > 0 && <br />}
          {line}
        </Fragment>
      ))}
    </Alert>
  );
}

const APPLY_MESSAGE =
  "The firewall rule configuration has been changed.<br />You must apply the changes in order for them to take effect.";

export function FirewallScrub() {
  const t = useTranslations();
  const [data, setData] = useState<ListData>();
  const [general, setGeneral] = useState<Form>({});
  const [selected, setSelected] = useState<number[]>([]);
  const [deleting, setDeleting] = useState<number | "x">();
  const [failure, setFailure] = useState<string>();
  const [failedSteps, setFailedSteps] = useState<string[]>();
  const [search, setSearch] = useState(window.location.search);

  const load = useCallback(() => {
    call<ListData>("GET", `${LIST}${search}`).then(
      (found) => {
        setData(found);
        setGeneral({
          scrubnodf: found.scrubnodf,
          scrubrnid: found.scrubrnid,
          scrub_interface_disable: found.scrub_interface_disable,
        });
        setSelected([]);
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, [search]);
  useEffect(load, [load]);

  const send = async (body: Record<string, unknown>) => {
    setFailure(undefined);
    try {
      const answer = await call<Answer>("POST", LIST, body);
      setFailedSteps(answer.failed_steps);
      if (answer.location) {
        navigate(answer.location);
        setSearch(new URL(answer.location, window.location.origin).search);
      }
      load();
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };
  const act = (action: string, id?: number) =>
    send({
      act: action,
      id: id === undefined ? "" : String(id),
      rule: selected.map(String),
    });

  if (!data)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  const onChange = (key: string, value: unknown) =>
    setGeneral((current) => ({ ...current, [key]: value }));
  const choose = (id: number, on: boolean) =>
    setSelected((current) =>
      on ? [...current, id] : current.filter((other) => other !== id),
    );
  const allChosen =
    data.rules.length > 0 && selected.length === data.rules.length;
  const chooseAll = (on: boolean) =>
    setSelected(on ? data.rules.map((rule) => rule.id) : []);
  const edit = (rule: Rule) => navigate(`${EDIT_PAGE}?id=${String(rule.id)}`);
  // The header's last cell: Add, and the bulk move and delete.
  const bulk = (
    <>
      <PageLink
        href={EDIT_PAGE}
        label={t("Add")}
        icon={<AddIcon fontSize="small" />}
      />
      <IconButton
        size="small"
        aria-label={t("Move selected rules to end")}
        title={t("Move selected rules to end")}
        onClick={() => void act("move", data.rules.length)}
      >
        <KeyboardDoubleArrowDownIcon fontSize="small" />
      </IconButton>
      <IconButton
        size="small"
        aria-label={t("delete selected rules")}
        title={t("delete selected rules")}
        onClick={() => setDeleting("x")}
      >
        <DeleteIcon fontSize="small" />
      </IconButton>
    </>
  );
  const columns: ListColumn<Rule>[] = [
    {
      id: "select",
      header: (
        <Checkbox
          size="small"
          slotProps={{ input: { "aria-label": t("Select all") } }}
          checked={allChosen}
          onChange={(event) => chooseAll(event.target.checked)}
        />
      ),
      cellProps: { sx: { whiteSpace: "nowrap" } },
      // A phone's card has the checkbox itself, and the toggle in its Actions.
      card: "hide",
      cell: (rule) => (
        <>
          <Checkbox
            size="small"
            slotProps={{ input: { "aria-label": t("Select") } }}
            checked={selected.includes(rule.id)}
            onChange={(event) => choose(rule.id, event.target.checked)}
          />
          <IconButton
            size="small"
            aria-label={rule.disabled ? t("Enable") : t("Disable")}
            title={rule.disabled ? t("Enable") : t("Disable")}
            onClick={() => void act("toggle", rule.id)}
          >
            <PlayArrowIcon
              fontSize="small"
              color={rule.disabled ? "disabled" : "success"}
            />
          </IconButton>
        </>
      ),
    },
    {
      id: "interfaces",
      header: t("Interfaces"),
      card: "title",
      cellProps: {
        sx: {
          whiteSpace: "nowrap",
          overflow: "hidden",
          textOverflow: "ellipsis",
          maxWidth: "30ch",
        },
      },
      cell: (rule) => rule.interfaces,
    },
    {
      id: "src",
      header: t("Source"),
      card: "labelled",
      cell: (rule) => <NetworkCell cell={rule.src} />,
    },
    {
      id: "dst",
      header: t("Destination"),
      card: "labelled",
      cell: (rule) => <NetworkCell cell={rule.dst} />,
    },
    { id: "descr", header: t("Description"), cell: (rule) => rule.descr },
    {
      id: "commands",
      header: bulk,
      headerProps: { sx: { whiteSpace: "nowrap" } },
      cellProps: { sx: { whiteSpace: "nowrap" } },
      card: "hide",
      cell: (rule) => (
        <>
          <IconButton
            size="small"
            aria-label={t("Move selected rules before this rule")}
            title={t("Move selected rules before this rule")}
            onClick={() => void act("move", rule.id)}
          >
            <WestIcon fontSize="small" />
          </IconButton>
          <PageLink
            href={`${EDIT_PAGE}?id=${String(rule.id)}`}
            label={t("Edit")}
            icon={<EditIcon fontSize="small" />}
          />
          <IconButton
            size="small"
            aria-label={t("Delete")}
            title={t("Delete")}
            onClick={() => setDeleting(rule.id)}
          >
            <DeleteIcon fontSize="small" />
          </IconButton>
          <PageLink
            href={`${EDIT_PAGE}?dup=${String(rule.id)}`}
            label={t("Clone")}
            icon={<ContentCopyIcon fontSize="small" />}
          />
        </>
      ),
    },
  ];

  const saveGeneral = () => {
    const body: Record<string, unknown> = { act: "edit", Submit: "Save" };
    for (const name of ["scrubnodf", "scrubrnid", "scrub_interface_disable"])
      if (ticked(general[name])) body[name] = "yes";
    void send(body);
  };

  return (
    <Stack spacing={2}>
      {data.savemsg && <Alert severity="info">{data.savemsg}</Alert>}
      {data.dirty && (
        <ApplyBox
          message={APPLY_MESSAGE}
          onApply={() => void send({ apply: "Apply changes" })}
        />
      )}
      <FailedSteps steps={failedSteps} />
      {failure && <Alert severity="error">{failure}</Alert>}
      <Section title={t("General settings")}>
        <CheckRow
          form={general}
          onChange={onChange}
          name="scrub_interface_disable"
          title={t("Disable interface scrub")}
          label=""
        />
        {!ticked(general.scrub_interface_disable) && (
          <>
            <CheckRow
              form={general}
              onChange={onChange}
              name="scrubnodf"
              title={t("IP Do-Not-Fragment")}
              label=""
            />
            <CheckRow
              form={general}
              onChange={onChange}
              name="scrubrnid"
              title={t("IP Random id")}
              label=""
            />
          </>
        )}
        <Row title="" sticky>
          <Button variant="contained" onClick={saveGeneral}>
            {t("Save")}
          </Button>
        </Row>
      </Section>
      <Paper variant="outlined">
        <ListTable
          size="small"
          rows={data.rules}
          rowKey={(rule) => String(rule.id)}
          open={edit}
          columns={columns}
          // A phone's card shows the toggle's icon: the card's Actions hold the toggle.
          status={(rule) => (
            <PlayArrowIcon
              fontSize="small"
              color={rule.disabled ? "disabled" : "success"}
              titleAccess={rule.disabled ? t("Enable") : t("Disable")}
            />
          )}
          commands={(rule) => [
            {
              command: "toggle",
              label: rule.disabled ? t("Enable") : t("Disable"),
              run: () => void act("toggle", rule.id),
            },
            {
              command: "move",
              label: t("Move selected rules before this rule"),
              run: () => void act("move", rule.id),
            },
            { command: "edit", label: t("Edit"), run: () => edit(rule) },
            {
              command: "delete",
              label: t("Delete"),
              run: () => setDeleting(rule.id),
            },
            {
              command: "copy",
              label: t("Clone"),
              run: () => navigate(`${EDIT_PAGE}?dup=${String(rule.id)}`),
            },
          ]}
          select={{
            checked: (rule) => selected.includes(rule.id),
            onChange: (rule) => choose(rule.id, !selected.includes(rule.id)),
            all: {
              label: t("Select all"),
              checked: allChosen,
              onChange: () => chooseAll(!allChosen),
            },
          }}
          head={
            <TableRow>
              <TableCell colSpan={6}>
                <strong>{t("Detailed settings")}</strong>
              </TableCell>
            </TableRow>
          }
          // The header's Add and bulk buttons have no column on a phone's cards.
          phoneHead={
            <>
              <strong>{t("Detailed settings")}</strong>
              <Box>{bulk}</Box>
            </>
          }
          footer={[
            [
              {
                node: (
                  <>
                    <ListIcon
                      fontSize="small"
                      sx={{ verticalAlign: "middle" }}
                    />{" "}
                    {t("Alias (click to view/edit)")}
                  </>
                ),
                props: { colSpan: 6 },
              },
            ],
          ]}
        />
      </Paper>
      {deleting !== undefined && (
        <Confirm
          title={t("Rules")}
          question={
            deleting === "x"
              ? t("Do you really want to delete the selected rules?")
              : t("Do you really want to delete this rule?")
          }
          onNo={() => setDeleting(undefined)}
          onYes={() => {
            const target = deleting;
            setDeleting(undefined);
            void (target === "x" ? act("del_x") : act("del", target));
          }}
        />
      )}
    </Stack>
  );
}

export type Pair = [string, string];

interface Choices {
  interfaces: Pair[];
  protocols: string[];
  network_aliases: string[];
  port_aliases: string[];
  networks: Pair[];
  wkports: Pair[];
  tos: Pair[];
}

interface Stamp {
  time: string;
  username: string;
}

interface EditData {
  id: number | null;
  after: number | null;
  pconfig: Form;
  created: Stamp | null;
  updated: Stamp | null;
  choices: Choices;
}

/** A native select with the stock page's option groups. */
export function GroupSelect({
  label,
  value,
  groups,
  onChange,
}: {
  label: string;
  value: string;
  groups: [string | null, Pair[]][];
  onChange: (value: string) => void;
}) {
  const id = useId();
  return (
    <FormControl size="small" sx={{ minWidth: { xs: 0, md: 200 } }}>
      <InputLabel shrink htmlFor={id}>
        {label}
      </InputLabel>
      <NativeSelect
        value={value}
        onChange={(event: ChangeEvent<HTMLSelectElement>) =>
          onChange(event.target.value)
        }
        input={<OutlinedInput label={label} notched />}
        inputProps={{ id }}
      >
        {groups.map(([group, options]) => {
          const shown = options.map(([option, caption]) => (
            <option key={`${group ?? ""}:${option}`} value={option}>
              {caption}
            </option>
          ));
          return group === null ? (
            <Fragment key="">{shown}</Fragment>
          ) : (
            <optgroup key={group} label={group}>
              {shown}
            </optgroup>
          );
        })}
      </NativeSelect>
    </FormControl>
  );
}

/** The value the "other" choice stands for: what the select can't show as itself. */
const OTHER = "\u0000other";

/**
 * opnsense_legacy.js's `hook_ipv4v6()`: an address without a colon offers masks up to 32 (an
 * empty one, or one changed from IPv6, starts on 32; a mask it can't show becomes 24); an
 * IPv6 one offers them all (changed from IPv4, or empty, it starts on 64).
 */
export function hookIpv4v6(
  address: string,
  mask: string,
  type: "4" | "6" | undefined,
): { mask: string; type: "4" | "6" } {
  const within = (net: string, top: number) =>
    /^[0-9]+$/.test(net) && Number(net) >= 1 && Number(net) <= top;
  if (address.includes(":")) {
    const net =
      (type === undefined && address === "") || type === "4" ? "64" : mask;
    return { mask: within(net, 128) ? net : "64", type: "6" };
  }
  if ((type === undefined && address === "") || type === "6")
    return { mask: "32", type: "4" };
  return { mask: within(mask, 32) ? mask : "24", type: "4" };
}

/**
 * The hook's first run, on the page's load: from the stored mask, or from the select's first
 * option (128) when it holds none of them.
 */
export function loadedMask(address: string, stored: string) {
  const start =
    /^[0-9]+$/.test(stored) && Number(stored) >= 1 && Number(stored) <= 128
      ? stored
      : "128";
  return hookIpv4v6(address, start, undefined);
}

/**
 * An address and its mask, or one of the select's choices: `before` listed ahead of the
 * "Single host or Network" choice (the NAT target's "Interface address"), then `groups`.
 */
export function NetworkPicker({
  form,
  onChange,
  name,
  mask,
  label,
  addressLabel,
  before = [],
  groups,
}: {
  form: Form;
  onChange: (key: string, value: unknown) => void;
  name: string;
  mask: string;
  label: string;
  addressLabel: string;
  before?: Pair[];
  groups: [string | null, Pair[]][];
}) {
  const t = useTranslations();
  const value = text(form[name]);
  const known = [...before, ...groups.flatMap(([, options]) => options)].map(
    ([key]) => key,
  );
  const [single, setSingle] = useState(!known.includes(value));
  // The form's mask was hooked on load (see `loadedMask`); this is the family it found.
  const [family, setFamily] = useState(
    () => hookIpv4v6(value, text(form[mask]), undefined).type,
  );
  const setAddress = (address: string) => {
    onChange(name, address);
    const hooked = hookIpv4v6(address, text(form[mask]), family);
    setFamily(hooked.type);
    onChange(mask, hooked.mask);
  };
  return (
    <Stack
      direction="row"
      spacing={1}
      sx={{ alignItems: "center", flexWrap: "wrap" }}
    >
      <GroupSelect
        label={label}
        value={single ? OTHER : value}
        groups={[
          [null, [...before, [OTHER, t("Single host or Network")]]],
          ...groups,
        ]}
        onChange={(chosen) => {
          setSingle(chosen === OTHER);
          if (chosen !== OTHER) onChange(name, chosen);
        }}
      />
      {single && (
        <>
          <TextField
            size="small"
            label={addressLabel}
            slotProps={{ htmlInput: { "aria-label": addressLabel } }}
            value={value}
            onChange={(event) => setAddress(event.target.value)}
          />
          <Select
            label="/"
            value={text(form[mask])}
            options={bits(family === "6" ? 128 : 32)}
            onChange={(chosen) => onChange(mask, chosen)}
          />
        </>
      )}
    </Stack>
  );
}

/** A port: one of the aliases or well-known ports, or any other typed in. */
export function PortPicker({
  form,
  onChange,
  name,
  label,
  aliases,
  wkports,
  disabled,
}: {
  form: Form;
  onChange: (key: string, value: unknown) => void;
  name: string;
  label: string;
  aliases: string[];
  wkports: Pair[];
  disabled: boolean;
}) {
  const t = useTranslations();
  const value = text(form[name]);
  const known = [...aliases, "", ...wkports.map(([port]) => port)];
  const [other, setOther] = useState(!known.includes(value));
  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
      <GroupSelect
        label={label}
        value={disabled ? "" : other ? OTHER : value}
        groups={[
          [null, [[OTHER, `(${t("other")})`]]],
          [t("Aliases"), aliases.map((alias) => [alias, alias])],
          [t("Well-known ports"), [["", t("any")], ...wkports]],
        ]}
        onChange={(chosen) => {
          setOther(chosen === OTHER);
          if (chosen !== OTHER) onChange(name, chosen);
        }}
      />
      {other && !disabled && (
        <TextField
          size="small"
          label={label}
          value={value}
          onChange={(event) => onChange(name, event.target.value)}
        />
      )}
    </Stack>
  );
}

/** The editor's form as the stock page posts it. */
export function editPosted(
  form: Form,
  id: number | null,
  after: number | null,
) {
  const body: Record<string, unknown> = {
    id: id === null ? "" : String(id),
    after: after === null ? "" : String(after),
  };
  const ports = ["tcp", "udp", "tcp/udp"].includes(text(form.proto));
  const noscrub = ticked(form.noscrub);
  const boxes: Record<string, string> = {
    disabled: "yes",
    srcnot: "yes",
    dstnot: "yes",
    noscrub: "on",
    "no-df": "1",
    "random-id": "1",
  };
  const normalizations = [
    "max-mss",
    "set-tos",
    "min-ttl",
    "no-df",
    "random-id",
  ];
  for (const name of [
    "disabled",
    "direction",
    "proto",
    "srcnot",
    "src",
    "srcmask",
    "srcport",
    "dstnot",
    "dst",
    "dstmask",
    "dstport",
    "descr",
    "noscrub",
    "max-mss",
    "set-tos",
    "min-ttl",
    "no-df",
    "random-id",
  ]) {
    // Disabled controls aren't posted: the ports for other protocols, the normalizations
    // of a no-scrub rule.
    if (!ports && (name === "srcport" || name === "dstport")) continue;
    if (noscrub && normalizations.includes(name)) continue;
    const box = boxes[name];
    if (box !== undefined) {
      if (ticked(form[name])) body[name] = box;
    } else body[name] = text(form[name]);
  }
  const interfaces = text(form.interface);
  if (interfaces) body.interface = interfaces.split(",");
  body.Submit = "Save";
  return body;
}

export function FirewallScrubEdit() {
  const t = useTranslations();
  const [data, setData] = useState<EditData>();
  const [form, setForm] = useState<Form>({});
  const [showSrcPort, setShowSrcPort] = useState(false);
  const [errors, setErrors] = useState<string[]>();
  const [failure, setFailure] = useState<string>();
  const [busy, setBusy] = useState(false);
  const interfacesId = useId();

  useEffect(() => {
    call<EditData>("GET", `${EDIT}${window.location.search}`).then(
      (found) => {
        setData(found);
        const shown = { ...found.pconfig };
        for (const name of ["src", "dst"])
          shown[`${name}mask`] = loadedMask(
            text(shown[name]),
            text(shown[`${name}mask`]),
          ).mask;
        setForm(shown);
        setShowSrcPort(text(found.pconfig.srcport) !== "");
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);

  if (!data)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  const onChange = (key: string, value: unknown) =>
    setForm((current) => ({ ...current, [key]: value }));
  const choices = data.choices;
  const ports = ["tcp", "udp", "tcp/udp"].includes(text(form.proto));
  const chosen = text(form.interface).split(",").filter(Boolean);
  const save = async () => {
    setBusy(true);
    setFailure(undefined);
    try {
      const answer = await call<Answer>(
        "POST",
        EDIT,
        editPosted(form, data.id, data.after),
      );
      if (answer.result === "failed") {
        setErrors(answer.input_errors ?? []);
        window.scrollTo(0, 0);
      } else navigate(answer.location ?? LIST_PAGE);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Stack spacing={2}>
      {errors && <InputErrors errors={errors} />}
      {failure && <Alert severity="error">{failure}</Alert>}
      {busy && <LinearProgress />}
      <Section title={t("Edit Firewall scrub rule")}>
        <CheckRow
          form={form}
          onChange={onChange}
          name="disabled"
          title={t("Disabled")}
          label={t("Disable this rule")}
          help={t(
            "Set this option to disable this rule without removing it from the list.",
          )}
        />
        <Row title={t("Interface")}>
          <FormControl size="small" sx={{ minWidth: { xs: 0, md: 240 } }}>
            <InputLabel shrink htmlFor={interfacesId}>
              {t("Interface")}
            </InputLabel>
            <NativeSelect
              value={chosen}
              inputProps={{ id: interfacesId, multiple: true }}
              onChange={(event: ChangeEvent<HTMLSelectElement>) =>
                onChange(
                  "interface",
                  Array.from(event.target.selectedOptions)
                    .map((option) => option.value)
                    .join(","),
                )
              }
              input={<OutlinedInput label={t("Interface")} notched />}
            >
              {choices.interfaces.map(([name, descr]) => (
                <option key={name} value={name}>
                  {descr}
                </option>
              ))}
            </NativeSelect>
          </FormControl>
          {/* The stock selectpicker's button: its title, or the chosen options' text as it
              shows them. */}
          <FormHelperText>
            {chosen.length === 0
              ? t("Select interfaces...")
              : choices.interfaces
                  .filter(([name]) => chosen.includes(name))
                  .map(([, descr]) => descr)
                  .join(" , ")}
          </FormHelperText>
          <div>
            {t(
              "Choose on which interface packets must come in to match this rule.",
            )}
          </div>
        </Row>
        <Row title={t("Direction")}>
          <Select
            label={t("Direction")}
            value={text(form.direction)}
            options={[
              ["", t("Any")],
              ["in", t("In")],
              ["out", t("Out")],
            ]}
            onChange={(value) => onChange("direction", value)}
          />
        </Row>
        <Row title={t("Protocol")}>
          <Select
            label={t("Protocol")}
            value={text(form.proto)}
            options={choices.protocols.map((proto) => [
              proto.toLowerCase(),
              proto,
            ])}
            onChange={(value) => onChange("proto", value)}
          />
          <div>{t("Choose which IP protocol this rule should match.")}</div>
        </Row>
        <CheckRow
          form={form}
          onChange={onChange}
          name="srcnot"
          title={`${t("Source")} / ${t("Invert")}`}
          label=""
          help={t("Use this option to invert the sense of the match.")}
        />
        <Row title={t("Source")}>
          <NetworkPicker
            form={form}
            onChange={onChange}
            name="src"
            mask="srcmask"
            label={t("Source")}
            addressLabel={t("Source address")}
            groups={[
              [
                t("Aliases"),
                choices.network_aliases.map((alias) => [alias, alias]),
              ],
              [t("Networks"), choices.networks],
            ]}
          />
        </Row>
        <Row title={t("Source port")}>
          {showSrcPort ? (
            <PortPicker
              form={form}
              onChange={onChange}
              name="srcport"
              label={t("Source port")}
              aliases={choices.port_aliases}
              wkports={choices.wkports}
              disabled={!ports}
            />
          ) : (
            <Button variant="outlined" onClick={() => setShowSrcPort(true)}>
              {t("Advanced")}
            </Button>
          )}
        </Row>
        <CheckRow
          form={form}
          onChange={onChange}
          name="dstnot"
          title={`${t("Destination")} / ${t("Invert")}`}
          label=""
          help={t("Use this option to invert the sense of the match.")}
        />
        <Row title={t("Destination")}>
          <NetworkPicker
            form={form}
            onChange={onChange}
            name="dst"
            mask="dstmask"
            label={t("Destination")}
            addressLabel={t("Destination address")}
            groups={[
              [
                t("Aliases"),
                choices.network_aliases.map((alias) => [alias, alias]),
              ],
              [t("Networks"), choices.networks],
            ]}
          />
        </Row>
        <Row title={t("Destination port")}>
          <PortPicker
            form={form}
            onChange={onChange}
            name="dstport"
            label={t("Destination port")}
            aliases={choices.port_aliases}
            wkports={choices.wkports}
            disabled={!ports}
          />
          <div>
            {t(
              "Specify the port or port range for the destination of the packet for this mapping.",
            )}
            <br />
            {t("To specify a range, use from:to (example 81:85).")}
          </div>
        </Row>
        <Row title={t("Description")}>
          <TextField
            size="small"
            label={t("Description")}
            value={text(form.descr)}
            onChange={(event) => onChange("descr", event.target.value)}
          />
        </Row>
      </Section>
      <Section title={t("Normalizations")}>
        <CheckRow
          form={form}
          onChange={onChange}
          name="noscrub"
          title={t("No scrub (NOT)")}
          label=""
        />
        {!ticked(form.noscrub) && (
          <>
            <Row title={t("Max mss")}>
              <TextField
                size="small"
                label={t("Max mss")}
                value={text(form["max-mss"])}
                onChange={(event) => onChange("max-mss", event.target.value)}
              />
            </Row>
            <Row title={t("TOS / DSCP")}>
              <Select
                label={t("TOS / DSCP")}
                value={text(form["set-tos"])}
                options={choices.tos}
                onChange={(value) => onChange("set-tos", value)}
              />
            </Row>
            <Row title={t("Minimum TTL")}>
              <TextField
                size="small"
                label={t("Minimum TTL")}
                value={text(form["min-ttl"])}
                onChange={(event) => onChange("min-ttl", event.target.value)}
              />
            </Row>
            <CheckRow
              form={form}
              onChange={onChange}
              name="no-df"
              title={t("Do not fragment")}
              label=""
            />
            <CheckRow
              form={form}
              onChange={onChange}
              name="random-id"
              title={t("Random ID")}
              label=""
            />
          </>
        )}
      </Section>
      <Paper variant="outlined">
        <Table sx={STACKED_TABLE} size="small">
          <TableBody sx={STACKED_BODY}>
            {(data.created ?? data.updated) && (
              <TableRow sx={STACKED_ROW}>
                <TableCell sx={STACKED_CELL} colSpan={2}>
                  <strong>{t("Rule Information")}</strong>
                </TableCell>
              </TableRow>
            )}
            {data.created && (
              <Row title={t("Created")}>
                {`${data.created.time} (${data.created.username})`}
              </Row>
            )}
            {data.updated && (
              <Row title={t("Updated")}>
                {`${data.updated.time} (${data.updated.username})`}
              </Row>
            )}
            <Row title="" sticky>
              <Box sx={{ display: "flex", gap: 1 }}>
                <Button
                  variant="contained"
                  disabled={busy}
                  onClick={() => void save()}
                >
                  {t("Save")}
                </Button>
                <Button variant="outlined" onClick={() => navigate(LIST_PAGE)}>
                  {t("Cancel")}
                </Button>
              </Box>
            </Row>
          </TableBody>
        </Table>
      </Paper>
    </Stack>
  );
}
