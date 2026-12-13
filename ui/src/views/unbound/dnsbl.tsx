// views/OPNsense/Unbound/dnsbl.volt: Services: Unbound DNS: Blocklist. Two tabs, the URL's
// hash picking one (each pick put in the history): Blocklists, the policies' grid over the
// dnsbl form, and Tester (26.7.11), the dnsblTester form's domains and source posted to
// `diagnostics/test_blocklist` (the domains comma-joined), each domain's answer a row of the
// grid below it. Apply (`service/dnsbl`) is left off the Tester tab.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { FormBody, type View } from "../../forms/FormBody";
import { fromModel, type ModelData } from "../../forms/model";
import type { FieldValue, FormDefinition } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { type ListColumn, ListTable } from "../../table/ListTable";
import { Expand } from "../interface/overview_cells";
import { SETTINGS, UnboundService } from "./shared";

const TABS = ["blocklists", "blocklist_tester"] as const;
type Kind = (typeof TABS)[number];

const tabOf = (hash: string): Kind =>
  (TABS as readonly string[]).includes(hash) ? (hash as Kind) : "blocklists";

const TESTER = "dnsbltester.settings.";

/** The answer grid's columns (dnsbl.volt's #grid-domains), each a row field and its title. */
const COLUMNS: [string, string][] = [
  ["domain", "Domain"],
  ["status", "Status"],
  ["action", "Action"],
  ["bl", "Blocklist"],
  ["category", "Category"],
  ["description", "Description"],
  ["prio", "Priority"],
  ["source_nets", "Source nets"],
  ["address", "Return address"],
  ["rcode", "Rcode"],
];

/** Where a column goes on a card: the domain is the title and the status its state; the
 * action says itself; the rest are bare values (a priority, an Rcode), so they carry
 * their header. */
const cardOf = (key: string) =>
  key === "domain" || key === "action"
    ? undefined
    : key === "status"
      ? ("status" as const)
      : ("labelled" as const);

const cell = (value: unknown) =>
  value === undefined || value === null ? "" : String(value);

/** The Tester tab (26.7.11): the dnsblTester form's domains and source, and one row per
 * domain the blocklist answers for. */
function Tester({ form }: { form: FormDefinition }) {
  const t = useTranslations();
  const [model, setModel] = useState<ModelData>(() => fromModel({}, form));
  const [view, setView] = useState<View>({
    advanced: false,
    help: false,
    tab: 0,
  });
  const [busy, setBusy] = useState(false);
  const [rows, setRows] = useState<Record<string, unknown>[]>([]);
  const [failure, setFailure] = useState<string>();
  const change = (id: string, value: FieldValue) =>
    setModel((current) => ({
      ...current,
      values: { ...current.values, [id]: value },
    }));
  const test = async () => {
    const domains = model.values[`${TESTER}domains`];
    const source = model.values[`${TESTER}source`];
    setBusy(true);
    setFailure(undefined);
    try {
      const answer = await call<unknown>(
        "POST",
        "/api/unbound/diagnostics/test_blocklist",
        {
          domain: (Array.isArray(domains) ? domains : []).join(","),
          src: typeof source === "string" ? source : "",
        },
      );
      // The rows are replaced only by an answer with some.
      if (Array.isArray(answer) && answer.length > 0)
        setRows(answer as Record<string, unknown>[]);
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Stack spacing={2}>
      <FormBody
        form={form}
        model={model}
        errors={{}}
        view={view}
        onView={setView}
        onChange={change}
      />
      <Box>
        <Button
          variant="contained"
          disabled={busy}
          onClick={() => void test()}
          endIcon={busy ? <CircularProgress size={16} /> : null}
        >
          {t("Test")}
        </Button>
      </Box>
      {failure && <Alert severity="error">{failure}</Alert>}
      {/* One row per domain: the answer's keys, so each once. */}
      <ListTable
        size="small"
        rows={rows}
        rowKey={(row) => cell(row.domain)}
        columns={COLUMNS.map(
          ([key, title]): ListColumn<Record<string, unknown>> => ({
            id: key,
            header: t(title),
            card: cardOf(key),
            cell: (row) =>
              key === "source_nets" ? (
                <Expand value={row[key]} />
              ) : (
                cell(row[key])
              ),
          }),
        )}
      />
    </Stack>
  );
}

export function UnboundDnsbl({ tab = "" }: { tab?: string }) {
  const t = useTranslations();
  const [shown, setShown] = useState<Kind>(() => tabOf(tab));
  const [applied, setApplied] = useState(0);
  const dialog = useForm("OPNsense", "Unbound", "dnsbl");
  const grid = useFormGrid("OPNsense", "Unbound", "dnsbl", "dnsbl");
  const tester = useForm("OPNsense", "Unbound", "dnsblTester");
  const failed = [dialog, grid, tester].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (
    !dialog ||
    !grid ||
    !tester ||
    dialog instanceof Error ||
    grid instanceof Error ||
    tester instanceof Error
  )
    return <LinearProgress />;
  return (
    <Stack spacing={2}>
      <UnboundService refresh={applied} />
      <Tabs
        value={shown}
        onChange={(_, next: Kind) => {
          setShown(next);
          window.history.pushState(null, "", `#${next}`);
        }}
      >
        <Tab value="blocklists" label={t("Blocklists")} />
        <Tab value="blocklist_tester" label={t("Tester")} />
      </Tabs>
      <Box hidden={shown !== "blocklists"}>
        <ModelGrid
          grid={grid}
          dialog={dialog}
          title={t("Edit Blocklist")}
          apply="/api/unbound/service/dnsbl"
          onApplied={() => setApplied((count) => count + 1)}
          endpoints={{
            search: `${SETTINGS}searchDnsbl/`,
            get: `${SETTINGS}getDnsbl/`,
            set: `${SETTINGS}setDnsbl/`,
            add: `${SETTINGS}addDnsbl/`,
            del: `${SETTINGS}delDnsbl/`,
            toggle: `${SETTINGS}toggleDnsbl/`,
          }}
        />
      </Box>
      <Box hidden={shown !== "blocklist_tester"}>
        <Tester form={tester} />
      </Box>
    </Stack>
  );
}
