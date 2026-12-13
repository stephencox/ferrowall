// views/OPNsense/Unbound/overview.volt: Reporting: Unbound DNS. Three tabs: Overview (the
// totals since the statistics started, the queries over 24, 12 or 1 hours, the top 10
// clients as bubbles a click drills into, and the top passed and blocked domains, each
// with a quick action), Details (the query log, `overview/search_queries`, with the same
// quick action on passed and blocked queries) and Settings (statistics on or off, Apply
// saving then `service/reconfigure_general`, and Reset DNS Data). With statistics off only
// Settings shows, under a warning. The chart and list choices are kept in localStorage
// under the stock page's keys.
import SettingsIcon from "@mui/icons-material/Settings";
import CloseIcon from "@mui/icons-material/Close";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Chip from "@mui/material/Chip";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControlLabel from "@mui/material/FormControlLabel";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import List from "@mui/material/List";
import ListItem from "@mui/material/ListItem";
import Paper from "@mui/material/Paper";
import NativeSelect from "@mui/material/NativeSelect";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import Typography from "@mui/material/Typography";
import { useCallback, useEffect, useState } from "react";
import { call } from "../../api";
import { TimeChart, type Series, type TimePoint } from "../../charts/TimeChart";
import { describe } from "../../forms/describe";
import { ModelForm } from "../../forms/ModelForm";
import { useForm } from "../../forms/useForm";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row, type SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { usePhone } from "../../phone";
import { useRequest } from "../../request";
import { ListTable } from "../../table/ListTable";
import { SETTINGS, UnboundService } from "./shared";

const API = "/api/unbound/overview/";

type Policies = Record<
  string,
  {
    enabled?: string;
    description?: string;
    allowlists?: string;
    blocklists?: string;
    source_nets?: string;
    type?: string;
  }
>;

interface Stat {
  total?: number | string;
  pcnt?: number | string;
  blocklist?: string;
  category?: string;
  latest_policy_uuid?: string;
}

interface Totals {
  total?: number;
  blocklist_size?: number;
  resolved?: Stat;
  blocked?: Stat;
  start_time?: number;
  top?: Record<string, Stat>;
  top_blocked?: Record<string, Stat>;
}

/** The stock page's localStorage, read and written only where the browser lets it. */
function remembered(key: string, fallback: string): string {
  try {
    return (
      window.localStorage.getItem(`api.unbound.overview.${key}`) ?? fallback
    );
  } catch {
    return fallback;
  }
}

function remember(key: string, value: string) {
  try {
    window.localStorage.setItem(`api.unbound.overview.${key}`, value);
  } catch {
    // A browser without storage keeps the choice for the page's life only.
  }
}

/** An interval's length in seconds for a period: a minute for one hour, else ten. */
const interval = (period: string) => (period === "1" ? 60 : 600);

/** `formatQueryData()`: the totals and blocked counts as two series, a closing step
 * after the last; zero as 0.1 on a log scale. */
export function querySeries(
  data: Record<string, { total?: number; blocked?: number }>,
  period: string,
  logarithmic: boolean,
  t: (text: string) => string,
): Series[] {
  const floor = (value: number) => (logarithmic && value === 0 ? 0.1 : value);
  const total: TimePoint[] = [];
  const blocked: TimePoint[] = [];
  for (const [key, counts] of Object.entries(data)) {
    total.push({ x: Number(key) * 1000, y: floor(counts.total ?? 0) });
    blocked.push({ x: Number(key) * 1000, y: floor(counts.blocked ?? 0) });
  }
  const last = total.at(-1);
  if (last) {
    const step = {
      x: last.x + interval(period) * 1000,
      y: logarithmic ? 0.1 : 0,
    };
    total.push(step);
    blocked.push({ ...step });
  }
  return [
    { label: t("Total"), points: total },
    { label: t("Blocked"), points: blocked },
  ];
}

/** `formatClientData()`: a series per client (named by its host name when one is
 * known), a bubble where it asked, the client's address kept for the drill-down. */
export function clientSeries(
  data: Record<string, Record<string, { count?: number; hostname?: string }>>,
  period: string,
  logarithmic: boolean,
): Series[] {
  const clients = [
    ...new Set(Object.values(data).flatMap((slot) => Object.keys(slot))),
  ];
  const empty = logarithmic ? 0.1 : null;
  return clients.map((client) => {
    let label = client;
    const points: TimePoint[] = [];
    for (const [key, slot] of Object.entries(data)) {
      const seen = slot[client];
      if (seen && label === client && seen.hostname) label = seen.hostname;
      points.push({
        x: Number(key) * 1000,
        y: seen ? (seen.count ?? 0) : empty,
        r: seen ? 4 : 0,
        z: seen ? client : null,
      });
    }
    const last = points.at(-1);
    if (last)
      points.push({ x: last.x + interval(period) * 1000, y: empty, r: 0 });
    return { label, points };
  });
}

/** The quick action's choice per policy (`refreshPoliciesDialog()`): block or allow. */
export function quickAction(
  policy: Policies[string],
  policyUuid: string,
  domain: string,
  applied: string,
  matchedUuid: string,
  blocklist: string,
): "block" | "allow" {
  const items = (csv?: string) =>
    new Set((csv ?? "").split(",").map((item) => item.trim()));
  const allowed = items(policy.allowlists).has(domain);
  const blocked = items(policy.blocklists).has(domain);
  if (applied === "Pass") return blocked ? "allow" : "block";
  if (applied === "Block") {
    if (allowed) return "block";
    if (blocked || matchedUuid === policyUuid) return "allow";
    if (
      blocklist !== "" &&
      (policy.type ?? "")
        .split(",")
        .map((code) => code.trim())
        .includes(blocklist)
    )
      return "allow";
  }
  return "block";
}

interface Asked {
  domain: string;
  uuid: string;
  applied: string;
  blocklist: string;
  category: string;
}

/** The quick action dialog: each enabled policy, and a button to block or allow. */
function PoliciesDialog({
  asked,
  onClose,
}: {
  asked: Asked;
  onClose: () => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  const [policies, setPolicies] = useState<Policies>();
  const [failure, setFailure] = useState<string>();
  const domain = asked.domain.replace(/\.$/, "");
  const load = useCallback(
    () =>
      call<Policies>("GET", `${API}get_policies`).then(
        setPolicies,
        (e: unknown) => setFailure(describe(e)),
      ),
    [],
  );
  useEffect(() => {
    void load();
  }, [load]);
  const act = (uuid: string, type: string) =>
    call<unknown>("POST", `${SETTINGS}update_blocklist`, {
      domain,
      uuid,
      type,
    }).then(load, (e: unknown) => setFailure(describe(e)));
  const enabled = Object.entries(policies ?? {}).filter(
    ([, policy]) => policy.enabled !== "0",
  );
  const any = Object.values(policies ?? {}).some(
    (policy) => policy.enabled === "1",
  );
  /** A policy's quick action: its label and colour, and the update it posts. */
  const actionOf = (uuid: string, policy: Policies[string]) => {
    const action = quickAction(
      policy,
      uuid,
      domain,
      asked.applied,
      asked.uuid,
      asked.blocklist,
    );
    return {
      label: action === "block" ? t("Block") : t("Allow"),
      color: action === "block" ? ("error" as const) : ("info" as const),
      run: () =>
        void act(uuid, action === "block" ? "blocklists" : "allowlists"),
    };
  };
  return (
    <Dialog fullScreen={phone} open onClose={onClose} fullWidth maxWidth="md">
      <DialogTitle>{asked.domain}</DialogTitle>
      <DialogContent>
        {failure && <Alert severity="error">{failure}</Alert>}
        {policies && !any && (
          <Typography>
            {t(
              "There are no blocklist policies defined. You can create them %shere%s",
            )
              .split("%s")
              .map((part, index) =>
                index === 1 ? (
                  <Link key="here" href="/ui/unbound/dnsbl/index#blocklists">
                    {part}
                  </Link>
                ) : (
                  part
                ),
              )}
          </Typography>
        )}
        {policies && any && (
          <Stack spacing={1}>
            {asked.blocklist !== "" && (
              <Typography>
                {t("Blocklist match:")}{" "}
                {asked.category
                  ? `${asked.blocklist} - ${asked.category}`
                  : asked.blocklist}
              </Typography>
            )}
            <ListTable
              size="small"
              rows={enabled}
              rowKey={([uuid]) => uuid}
              columns={[
                {
                  id: "policy",
                  header: t("Policy"),
                  cell: ([uuid, policy]) =>
                    uuid === asked.uuid
                      ? `${policy.description ?? ""} (${t("matched")})`
                      : policy.description,
                },
                {
                  id: "nets",
                  header: t("Source net(s)"),
                  cell: ([, policy]) => policy.source_nets,
                },
                {
                  id: "action",
                  header: t("Action"),
                  // On a phone the action is the card's Actions menu.
                  card: "hide",
                  cell: ([uuid, policy]) => {
                    const { label, color, run } = actionOf(uuid, policy);
                    return (
                      <Button
                        size="small"
                        color={color}
                        aria-label={label}
                        title={label}
                        onClick={run}
                      >
                        {label}
                      </Button>
                    );
                  },
                },
              ]}
              commands={([uuid, policy]) => {
                const { label, run } = actionOf(uuid, policy);
                return [{ command: "action", label, run }];
              }}
            />
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t("Close")}</Button>
      </DialogActions>
    </Dialog>
  );
}

/** A top list: `maximum` lines, numbered, each domain with its count and share. */
function TopList({
  title,
  entries,
  maximum,
  policies,
  blocked,
  onAsk,
}: {
  title: string;
  entries: Record<string, Stat>;
  maximum: number;
  policies: Policies;
  blocked: boolean;
  onAsk: (asked: Asked) => void;
}) {
  const t = useTranslations();
  const listed = Object.entries(entries);
  const any = Object.values(policies).some((policy) => policy.enabled === "1");
  const ranks = Array.from({ length: maximum }, (_, index) => index + 1);
  return (
    <Paper variant="outlined" sx={{ flex: 1 }}>
      <List dense>
        <ListItem>
          <Typography sx={{ fontWeight: "bold" }}>{title}</Typography>
        </ListItem>
        {ranks.map((rank) => {
          const [domain, stat] = listed[rank - 1] ?? [];
          // An empty place is its rank, as it reads.
          if (!domain || !stat)
            return (
              <ListItem key={`${String(rank)}.`}>
                {`${String(rank)}. `}0 (0.0%)
              </ListItem>
            );
          const uuid = blocked ? (stat.latest_policy_uuid ?? "") : "";
          const policy = uuid && uuid in policies ? policies[uuid] : undefined;
          return (
            <ListItem
              key={domain}
              secondaryAction={
                <Stack direction="row" sx={{ alignItems: "center" }}>
                  <Typography variant="body2">
                    {`${String(stat.total ?? 0)} (${String(stat.pcnt ?? 0)}%)`}
                  </Typography>
                  {any && (
                    <IconButton
                      size="small"
                      aria-label={t("Quick action")}
                      title={t("Quick action")}
                      onClick={() =>
                        onAsk({
                          domain,
                          uuid,
                          applied: blocked ? "Block" : "Pass",
                          blocklist: stat.blocklist ?? "",
                          category: stat.category ?? "",
                        })
                      }
                    >
                      <SettingsIcon fontSize="small" />
                    </IconButton>
                  )}
                </Stack>
              }
            >
              {`${String(rank)}. ${domain} ${policy ? `(${policy.description ?? ""})` : ""}`}
            </ListItem>
          );
        })}
      </List>
    </Paper>
  );
}

function PeriodChart({
  title,
  storage,
  logStorage,
  clients,
  onPoint,
}: {
  title: string;
  storage: string;
  logStorage: string;
  clients: boolean;
  onPoint?: (series: Series, point: TimePoint, period: string) => void;
}) {
  const t = useTranslations();
  const [period, setPeriod] = useState(() => remembered(storage, "24"));
  const [logarithmic, setLogarithmic] = useState(
    () => remembered(logStorage, "false") === "true",
  );
  const [data, setData] = useState<Record<string, never>>();
  useEffect(() => {
    call<Record<string, never>>(
      "GET",
      `${API}rolling/${period}${clients ? "/1" : ""}`,
    ).then(setData, () => setData({}));
  }, [period, clients]);
  const series = !data
    ? []
    : clients
      ? clientSeries(data, period, logarithmic)
      : querySeries(data, period, logarithmic, t);
  return (
    <Stack spacing={1}>
      <Stack direction="row" spacing={2} sx={{ alignItems: "center" }}>
        <Typography sx={{ fontWeight: "bold" }}>{title}</Typography>
        <NativeSelect
          value={period}
          inputProps={{ "aria-label": title }}
          onChange={(event) => {
            setPeriod(event.target.value);
            remember(storage, event.target.value);
          }}
        >
          <option value="24">{t("24 Hours")}</option>
          <option value="12">{t("12 Hours")}</option>
          <option value="1">{t("1 Hour")}</option>
        </NativeSelect>
        <FormControlLabel
          control={
            <Checkbox
              checked={logarithmic}
              onChange={(event) => {
                setLogarithmic(event.target.checked);
                remember(logStorage, String(event.target.checked));
              }}
            />
          }
          label={t("Logarithmic")}
        />
      </Stack>
      <TimeChart
        title={title}
        series={series}
        logarithmic={logarithmic}
        bubbles={clients}
        onPoint={onPoint && ((one, point) => onPoint(one, point, period))}
      />
    </Stack>
  );
}

/** The client drill-down a bubble's click sets: the client, its slot and its label. */
interface Drill {
  client: string;
  start: number;
  end: number;
  label: string;
}

function Overview({
  onAsk,
  onDrill,
}: {
  onAsk: (asked: Asked) => void;
  onDrill: (drill: Drill) => void;
}) {
  const t = useTranslations();
  const [maximum, setMaximum] = useState(() =>
    remembered("extendeddomains", "10"),
  );
  const [totals, setTotals] = useState<Totals>();
  const [policies, setPolicies] = useState<Policies>({});
  useEffect(() => {
    call<Totals>("GET", `${API}totals/${maximum}`).then(setTotals, () =>
      setTotals({}),
    );
    call<Policies>("GET", `${API}get_policies`).then(setPolicies, () =>
      setPolicies({}),
    );
  }, [maximum]);
  const share = (stat?: Stat) =>
    `${String(stat?.total ?? "")} (${String(stat?.pcnt ?? "")}%)`;
  const counters: [string, string][] = [
    [t("Total"), String(totals?.total ?? "")],
    [t("Resolved"), share(totals?.resolved)],
    [t("Blocked"), share(totals?.blocked)],
    [t("Size of blocklist"), String(totals?.blocklist_size ?? "")],
  ];
  return (
    <Stack spacing={3}>
      {totals?.start_time !== undefined && (
        <Typography variant="h6" component="h3">
          {`Starting from ${new Date(totals.start_time * 1000).toLocaleString()}`}
        </Typography>
      )}
      <Stack direction="row" spacing={2}>
        {counters.map(([label, value]) => (
          <Paper key={label} variant="outlined" sx={{ p: 2, flex: 1 }}>
            <Typography variant="h5" component="h2">
              {value}
            </Typography>
            <Typography variant="body2">{label}</Typography>
          </Paper>
        ))}
      </Stack>
      <PeriodChart
        title={t("Queries over the last ")}
        storage="timeperiod"
        logStorage="logqchart"
        clients={false}
      />
      <PeriodChart
        title={t("Top 10 client activity over the last ")}
        storage="timeperiodclients"
        logStorage="logcchart"
        clients
        onPoint={(one, point, period) =>
          point.z &&
          onDrill({
            client: point.z,
            start: point.x / 1000,
            end: point.x / 1000 + interval(period),
            label: one.label,
          })
        }
      />
      <Stack direction="row" spacing={2} sx={{ alignItems: "center" }}>
        <Typography sx={{ fontWeight: "bold" }}>
          {t("Number of domains")}
        </Typography>
        <NativeSelect
          value={maximum}
          inputProps={{ "aria-label": t("Number of domains") }}
          onChange={(event) => {
            setMaximum(event.target.value);
            remember("extendeddomains", event.target.value);
          }}
        >
          {["10", "25", "50", "75", "100"].map((count) => (
            <option key={count} value={count}>
              {t(count)}
            </option>
          ))}
        </NativeSelect>
      </Stack>
      {totals && (
        <Stack direction="row" spacing={2}>
          <TopList
            title={t("Top passed domains")}
            entries={totals.top ?? {}}
            maximum={Number(maximum)}
            policies={policies}
            blocked={false}
            onAsk={onAsk}
          />
          <TopList
            title={t("Top blocked domains")}
            entries={totals.top_blocked ?? {}}
            maximum={Number(maximum)}
            policies={policies}
            blocked
            onAsk={onAsk}
          />
        </Stack>
      )}
    </Stack>
  );
}

/** The query log's columns, as overview.volt's table heads them. */
function queriesGrid(t: (text: string) => string, dnssec: boolean): FormGrid {
  const column = (
    id: string,
    label: string,
    extra: Record<string, string> = {},
  ) => ({
    "column-id": id,
    label,
    type: "string",
    visible: "true",
    sortable: "true",
    identifier: "false",
    ...extra,
  });
  return {
    edit_dialog_id: "",
    table_id: "grid-queries",
    fields: [
      column("uuid", t("ID"), { identifier: "true", visible: "false" }),
      column("status", t("status"), { visible: "false", type: "numeric" }),
      column("time", t("Time"), { formatter: "timeformatter" }),
      column("client", t("Client")),
      column("family", t("Family"), { visible: "false" }),
      column("type", t("Type")),
      column("domain", t("Domain")),
      column("action", t("Action")),
      column("source", t("Source")),
      column("rcode", t("Return Code")),
      column("resolve_time_ms", t("Resolve time"), {
        formatter: "resolveformatter",
      }),
      column("ttl", t("TTL")),
      column("dnssec_status", t("DNSSEC Status"), {
        visible: dnssec ? "true" : "false",
      }),
      column("blocklist", t("Blocklist"), { formatter: "blocklist" }),
      column("policy", t("Policy")),
    ],
  };
}

/** `moment.unix(time).local().format('YYYY-MM-DD HH:mm:ss')`. */
export function localTime(seconds: number): string {
  const date = new Date(seconds * 1000);
  const two = (part: number) => String(part).padStart(2, "0");
  return `${String(date.getFullYear())}-${two(date.getMonth() + 1)}-${two(date.getDate())} ${two(date.getHours())}:${two(date.getMinutes())}:${two(date.getSeconds())}`;
}

function Details({
  drill,
  dnssec,
  onClear,
  onAsk,
}: {
  drill?: Drill;
  dnssec: boolean;
  onClear: () => void;
  onAsk: (asked: Asked) => void;
}) {
  const t = useTranslations();
  const requestHandler = useCallback(
    (request: SearchRequest) =>
      drill
        ? {
            ...request,
            client: drill.client,
            timeStart: drill.start,
            timeEnd: drill.end,
          }
        : { ...request },
    [drill],
  );
  return (
    <Stack spacing={1}>
      {drill && (
        <Box>
          <Chip
            label={`${drill.label} (${localTime(drill.start).slice(5, 16)} - ${localTime(drill.end).slice(5, 16)})`}
            onDelete={onClear}
            deleteIcon={<CloseIcon />}
          />
        </Box>
      )}
      <ModelGrid
        grid={queriesGrid(t, dnssec)}
        select={false}
        endpoints={{ search: `${API}search_queries/`, get: "" }}
        requestHandler={requestHandler}
        formatters={{
          timeformatter: (row) => localTime(Number(shownValue(row, "time"))),
          resolveformatter: (row) => `${shownValue(row, "resolve_time_ms")}ms`,
          blocklist: (row) =>
            row.category
              ? `${shownValue(row, "blocklist")} - ${shownValue(row, "category")}`
              : shownValue(row, "blocklist"),
        }}
        rowCommands={(row: Row) =>
          (row.action === "Pass" || row.action === "Block") && (
            <IconButton
              size="small"
              aria-label={t("Quick action")}
              title={t("Quick action")}
              onClick={() =>
                onAsk({
                  domain: shownValue(row, "domain"),
                  uuid: shownValue(row, "uuid"),
                  applied: shownValue(row, "action"),
                  blocklist: shownValue(row, "blocklist"),
                  category: shownValue(row, "category"),
                })
              }
            >
              <SettingsIcon fontSize="small" />
            </IconButton>
          )
        }
      />
    </Stack>
  );
}

type Kind = "overview" | "details" | "settings";

export function UnboundOverview() {
  const t = useTranslations();
  const form = useForm("OPNsense", "Unbound", "dnsreporting");
  const [enabled, setEnabled] = useState<boolean>();
  const [dnssec, setDnssec] = useState(false);
  const [shown, setShown] = useState<Kind>("overview");
  const [asked, setAsked] = useState<Asked>();
  const [drill, setDrill] = useState<Drill>();
  const [startups, setStartups] = useState(0);
  const [resetting, setResetting] = useState(false);
  const [failure, setFailure] = useState<string>();
  // The service's state and DNSSEC setting, read again after each start (`startups`).
  const [request] = useRequest({
    enabled: `${API}is_enabled`,
    settings: `${SETTINGS}get`,
    startups,
  });
  useEffect(() => {
    call<{ enabled?: string | number | boolean }>("GET", request.enabled).then(
      (answer) => {
        // `is_enabled.enabled == 0`, loosely.
        const on = !["0", "", "false"].includes(String(answer.enabled ?? "0"));
        setEnabled(on);
        setShown(on ? "overview" : "settings");
      },
      (e: unknown) => setFailure(describe(e)),
    );
    call<{ unbound?: { general?: { dnssec?: unknown } } }>(
      "GET",
      request.settings,
    ).then(
      (answer) => setDnssec(String(answer.unbound?.general?.dnssec) === "1"),
      () => undefined,
    );
  }, [request]);
  const reset = async () => {
    setResetting(false);
    try {
      await call<unknown>("POST", `${API}reset`, {});
      setStartups((count) => count + 1);
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    }
  };
  if (form instanceof Error)
    return <Alert severity="error">{form.message}</Alert>;
  if (!form || enabled === undefined) return <LinearProgress />;
  return (
    <Stack spacing={2}>
      <UnboundService refresh={startups} />
      {failure && <Alert severity="error">{failure}</Alert>}
      {!enabled && (
        <Alert severity="warning">
          {t("Local gathering of statistics is not enabled.")}
        </Alert>
      )}
      <Tabs
        value={shown}
        onChange={(_, next: Kind) => {
          if (next === "overview") setDrill(undefined);
          setShown(next);
        }}
      >
        {enabled && <Tab value="overview" label={t("Overview")} />}
        {enabled && <Tab value="details" label={t("Details")} />}
        <Tab value="settings" label={t("Settings")} />
      </Tabs>
      {enabled && shown === "overview" && (
        <Overview
          key={startups}
          onAsk={setAsked}
          onDrill={(next) => {
            setDrill(next);
            setShown("details");
          }}
        />
      )}
      {enabled && shown === "details" && (
        <Details
          drill={drill}
          dnssec={dnssec}
          onClear={() => setDrill(undefined)}
          onAsk={setAsked}
        />
      )}
      <Box hidden={shown !== "settings"}>
        <ModelForm
          form={form}
          get={`${SETTINGS}get`}
          set={`${SETTINGS}set`}
          apply="/api/unbound/service/reconfigure_general"
          onApplied={() => setStartups((count) => count + 1)}
        />
      </Box>
      <Box>
        <Button variant="outlined" onClick={() => setResetting(true)}>
          {t("Reset DNS Data")}
        </Button>
      </Box>
      <Dialog open={resetting} onClose={() => setResetting(false)}>
        <DialogContent>
          {t("Do you really want to reset the Unbound statistics data?")}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setResetting(false)}>{t("Cancel")}</Button>
          <Button color="error" onClick={() => void reset()}>
            {t("Yes")}
          </Button>
        </DialogActions>
      </Dialog>
      {asked && (
        <PoliciesDialog asked={asked} onClose={() => setAsked(undefined)} />
      )}
    </Stack>
  );
}
