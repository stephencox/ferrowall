// views/OPNsense/Kea/dhcpv4.volt and dhcpv6.volt: Services: Kea DHCP: Kea DHCPv4 / DHCPv6.
// The tabs (Settings, Subnets, v6's PD Pools, Reservations, Options, HA Peers), the hash
// naming one (`#reservations&search=…` searches, `#reservations?…` opens a new reservation
// with those values); each grid over its form grid as DhcpController names it, the
// reservations grouped by subnet (v6's PD pools too, its subnets by interface) with their
// CSV; and Apply, which saves the settings first. With manual_config on, only Settings and
// its own section show.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useEffect, useState, type ReactNode } from "react";
import { call } from "../../api";
import { describe, refused } from "../../forms/describe";
import type { Shown } from "../../forms/FormBody";
import { useModelForm } from "../../forms/ModelForm";
import type { FieldValue, FormDefinition, FormGrid } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { CsvImportDialog } from "../../grid/CsvImportDialog";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { hashParam } from "../firewall/rules_common";
import { groupedBy, groupHeading } from "./grouped";
import { KeaService, manualConfig, RECONFIGURE } from "./shared";

export type Family = "v4" | "v6";

/** The hash's tab: before its first `?` or `&`. */
function hashTab(): string {
  return window.location.hash.split(/[?&]/)[0] ?? "";
}

/** `#reservations?…`: the values a new reservation starts with. */
function reservationDefaults(
  family: Family,
): Record<string, FieldValue> | undefined {
  if (!window.location.hash.startsWith("#reservations?")) return undefined;
  const params = new URLSearchParams(window.location.hash.split("?")[1]);
  const keys =
    family === "v4"
      ? ["hostname", "ip_address", "hw_address", "client_id"]
      : ["hostname", "ip_address", "prefix", "duid", "hw_address"];
  const defaults: Record<string, FieldValue> = {};
  for (const key of keys) {
    const value = params.get(key);
    if (value !== null) defaults[`reservation.${key}`] = value;
  }
  // 26.7.11: a lease's subnet preselected, when it names one.
  const subnet = params.get("subnet_uuid");
  if (subnet) defaults["reservation.subnet"] = [subnet];
  return defaults;
}

/** A form and its form grid, loaded together. */
function useDialog(family: Family, base: string, id: string, root?: string) {
  const name = `dialog${base}${family === "v4" ? "4" : "6"}`;
  const dialog = useForm("OPNsense", "Kea", name);
  const grid = useFormGrid("OPNsense", "Kea", name, id, root);
  return { dialog, grid };
}

type Loaded = { dialog: FormDefinition; grid: FormGrid };

function loaded(
  pair: ReturnType<typeof useDialog>,
): Loaded | Error | undefined {
  if (pair.dialog instanceof Error) return pair.dialog;
  if (pair.grid instanceof Error) return pair.grid;
  if (!pair.dialog || !pair.grid) return undefined;
  return { dialog: pair.dialog, grid: pair.grid };
}

/** "dynamic" with its icon, as the v6 formatters draw an empty subnet or prefix. */
function Dynamic({ label }: { label: string }) {
  return <span>🔀 {label}</span>;
}

export function KeaDhcp({ family }: { family: Family }) {
  const t = useTranslations();
  const api = `/api/kea/dhcp${family}/`;
  const prefix = `dhcp${family}`;
  const settings = useForm(
    "OPNsense",
    "Kea",
    `generalSettings${family === "v4" ? "4" : "6"}`,
  );
  const subnet = useDialog(
    family,
    "Subnet",
    "subnet",
    `subnet${family === "v4" ? "4" : "6"}`,
  );
  const reservation = useDialog(
    family,
    "Reservation",
    "reservation",
    family === "v4" ? "reservation" : undefined,
  );
  const option = useDialog(family, "Option", "option", "option");
  const peer = useDialog(family, "Peer", "peer");
  const pdPool = useDialog(family, "PDPool", "pd_pool");
  const parts = [
    subnet,
    reservation,
    option,
    peer,
    ...(family === "v6" ? [pdPool] : []),
  ].map(loaded);
  const failed = [settings, ...parts].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!settings || settings instanceof Error || parts.some((part) => !part))
    return <LinearProgress />;
  const [subnets, reservations, options, peers, pdPools] = parts as Loaded[];
  return (
    <DhcpTabs
      family={family}
      api={api}
      prefix={prefix}
      settings={settings}
      subnets={subnets as Loaded}
      reservations={reservations as Loaded}
      options={options as Loaded}
      peers={peers as Loaded}
      pdPools={pdPools}
      t={t}
    />
  );
}

function DhcpTabs({
  family,
  api,
  prefix,
  settings,
  subnets,
  reservations,
  options,
  peers,
  pdPools,
  t,
}: {
  family: Family;
  api: string;
  prefix: string;
  settings: FormDefinition;
  subnets: Loaded;
  reservations: Loaded;
  options: Loaded;
  peers: Loaded;
  pdPools?: Loaded;
  t: (text: string) => string;
}) {
  const tabs: [string, string][] = [
    ["#settings", t("Settings")],
    ["#subnets", t("Subnets")],
    ...(family === "v6"
      ? ([["#pdpools", t("PD Pools")]] as [string, string][])
      : []),
    ["#reservations", t("Reservations")],
    ["#options", t("Options")],
    ["#ha-peers", t("HA Peers")],
  ];
  const known = (hash: string) => tabs.some(([tab]) => tab === hash);
  const [tab, setTab] = useState(() =>
    known(hashTab()) ? hashTab() : "#settings",
  );
  const [adding] = useState(() => reservationDefaults(family));
  const [phrase] = useState(() => hashParam("search"));
  const [applied, setApplied] = useState(0);
  const [applying, setApplying] = useState(false);
  const [warning, setWarning] = useState<string>();
  const [importing, setImporting] = useState(false);
  const [reload, setReload] = useState(0);
  const [dynamicSubnets, setDynamicSubnets] = useState<Set<string>>(new Set());
  const manual = manualConfig(prefix);
  const form = useModelForm(settings, `${api}get`, `${api}set`, manual);
  const manualOn = form.values?.[`${prefix}.general.manual_config`] === true;
  useEffect(() => {
    const follow = () => {
      if (known(hashTab())) setTab(hashTab());
    };
    window.addEventListener("hashchange", follow);
    return () => window.removeEventListener("hashchange", follow);
  });
  useEffect(() => {
    if (family !== "v6" || tab !== "#pdpools") return;
    // A PD pool on a dynamic subnet takes no prefix: the subnets say which are.
    void call<{ rows?: Row[] }>("POST", `${api}search_subnet`, {}).then(
      (answer) =>
        setDynamicSubnets(
          new Set(
            (answer.rows ?? [])
              .filter(
                (row) =>
                  row.dynamic_prefix === "1" || row.dynamic_prefix === true,
              )
              .map((row) => String(row.uuid)),
          ),
        ),
      () => undefined,
    );
  }, [family, tab, api]);
  const choose = (hash: string) => {
    setTab(hash);
    window.history.pushState(null, "", hash);
  };
  const apply = async () => {
    setWarning(undefined);
    setApplying(true);
    try {
      if (await form.save()) {
        setWarning(refused(await call<unknown>("POST", RECONFIGURE, {})));
        setApplied((count) => count + 1);
      }
    } catch (error: unknown) {
      setWarning(describe(error));
    } finally {
      setApplying(false);
    }
  };
  const field = family === "v4" ? "subnet4" : "subnet6";
  const subnetShown: Shown = (item, values) => {
    if ("children" in item) return true;
    const style = String(item.style || "");
    if (
      style.includes("option_data_autocollect") &&
      values[`${field}.option_data_autocollect`] === true
    )
      return false;
    if (
      style.includes("static_prefix") &&
      values[`${field}.dynamic_prefix`] === true
    )
      return false;
    return true;
  };
  const pdPoolShown: Shown = (item, values) => {
    if ("children" in item) return true;
    const style = String(item.style || "");
    return !(
      style.includes("static_prefix") &&
      dynamicSubnets.has(String(values["pd_pool.subnet"] ?? ""))
    );
  };
  const endpoints = (kind: string) => ({
    search: `${api}search_${kind}`,
    get: `${api}get_${kind}/`,
    set: `${api}set_${kind}/`,
    add: `${api}add_${kind}/`,
    del: `${api}del_${kind}/`,
  });
  const dynamic = (row: Row, empty: boolean, column: string): ReactNode =>
    empty ? <Dynamic label={t("dynamic")} /> : shownValue(row, column);
  const formatters = {
    interface: (row: Row, column: { "column-id": string }) =>
      shownValue(row, column["column-id"]) || t("Any"),
    subnet: (row: Row, column: { "column-id": string }) =>
      dynamic(row, shownValue(row, "subnet") === "", column["column-id"]),
    option_data_autocollect: (row: Row, column: { "column-id": string }) =>
      dynamic(row, row.option_data_autocollect === "1", column["column-id"]),
    pd_pool: (row: Row, column: { "column-id": string }) =>
      dynamic(
        row,
        shownValue(row, "prefix") === "" &&
          shownValue(row, "prefix_len") === "",
        column["column-id"],
      ),
  };
  const grids: Record<string, ReactNode> = {
    "#subnets": (
      <ModelGrid
        grid={subnets.grid}
        dialog={subnets.dialog}
        title={t("Edit Subnet")}
        endpoints={endpoints("subnet")}
        shown={subnetShown}
        formatters={formatters}
        initialPhrase={phrase}
        rows={
          family === "v6" ? (rows) => groupedBy("%interface", rows) : undefined
        }
        groupRow={(row) => groupHeading(row, "")}
      />
    ),
    "#reservations": (
      <>
        <ModelGrid
          grid={reservations.grid}
          dialog={reservations.dialog}
          title={t("Edit Reservation")}
          endpoints={endpoints("reservation")}
          formatters={formatters}
          initialPhrase={phrase}
          reload={reload}
          startAdding={adding !== undefined}
          addDefaults={adding}
          onSaved={() => window.history.replaceState(null, "", "#reservations")}
          rows={(rows) => groupedBy("%subnet", rows)}
          groupRow={(row) => groupHeading(row, "")}
          actions={
            <>
              <Button size="small" onClick={() => setImporting(true)}>
                {t("Import csv")}
              </Button>
              <Button
                size="small"
                component="a"
                href={`${api}download_reservations`}
                target="_blank"
              >
                {t("Export as csv")}
              </Button>
            </>
          }
        />
        <CsvImportDialog
          open={importing}
          title={t("Import Reservations")}
          endpoint={`${api}upload_reservations`}
          onClose={() => setImporting(false)}
          onDone={() => setReload((count) => count + 1)}
        />
      </>
    ),
    "#options": (
      <ModelGrid
        grid={options.grid}
        dialog={options.dialog}
        title={t("Edit Option")}
        endpoints={endpoints("option")}
        formatters={formatters}
        initialPhrase={phrase}
      />
    ),
    "#ha-peers": (
      <ModelGrid
        grid={peers.grid}
        dialog={peers.dialog}
        title={t("Edit Peer")}
        endpoints={endpoints("peer")}
        formatters={formatters}
        initialPhrase={phrase}
      />
    ),
    ...(pdPools
      ? {
          "#pdpools": (
            <ModelGrid
              grid={pdPools.grid}
              dialog={pdPools.dialog}
              title={t("Edit PD Pool")}
              endpoints={endpoints("pd_pool")}
              shown={pdPoolShown}
              formatters={formatters}
              initialPhrase={phrase}
              rows={(rows) => groupedBy("%subnet", rows)}
              groupRow={(row) => groupHeading(row, "")}
            />
          ),
        }
      : {}),
  };
  return (
    <Stack spacing={2}>
      <KeaService refresh={applied} />
      <Tabs value={tab} onChange={(_, value: string) => choose(value)}>
        {tabs
          .filter(([hash]) => hash === "#settings" || !manualOn)
          .map(([hash, label]) => (
            <Tab key={hash} value={hash} label={label} />
          ))}
      </Tabs>
      <Box sx={{ display: tab === "#settings" ? "block" : "none" }}>
        <Paper variant="outlined" sx={{ p: 2 }}>
          <Stack spacing={3}>{form.body}</Stack>
        </Paper>
      </Box>
      {tab !== "#settings" && <Box key={tab}>{grids[tab]}</Box>}
      {warning && <Alert severity="warning">{warning}</Alert>}
      <Box>
        <Button
          variant="contained"
          disabled={applying || form.busy}
          onClick={() => void apply()}
        >
          {t("Apply")}
        </Button>
      </Box>
    </Stack>
  );
}

export function KeaDhcpV4() {
  return <KeaDhcp family="v4" />;
}

export function KeaDhcpV6() {
  return <KeaDhcp family="v6" />;
}
