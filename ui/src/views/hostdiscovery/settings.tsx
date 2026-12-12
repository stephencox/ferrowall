// views/OPNsense/Hostdiscovery/settings.volt: Interfaces: Hostwatch. The Settings
// tab's `general` form, and the Discovered Hosts tab's grid (`hostdiscovery/service/search`,
// newest first unless sorted; built when first shown, searched again each time). Apply saves
// the form, then `hostdiscovery/service/reconfigure`, and signals the service widget; it is
// hidden on the hosts tab. The URL's `#settings` or `#hosts` picks the tab. Each host's name
// (26.7.10) is looked up once per address after a search, 50 addresses a call
// (`diagnostics/dns/reverse_lookup`): a spinner meanwhile, nothing when it resolves only to
// itself or the lookup fails.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useRef, useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { useModelForm } from "../../forms/ModelForm";
import type { FormDefinition, FormGrid } from "../../forms/types";
import { useForm } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row, type SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";

const TABS = ["settings", "hosts"];

/** "sort on last_seen by default"; one function for the page's life, as a new one is a new
 * search, and each answer's lookups re-render the page. */
function lastSeenFirst(request: SearchRequest) {
  return {
    ...request,
    sort:
      Object.keys(request.sort).length === 0
        ? { last_seen: "desc" }
        : request.sort,
  };
}

function hostsGrid(t: (text: string) => string): FormGrid {
  const column = (id: string, label: string, extra = {}) => ({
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
    table_id: "grid-hosts",
    fields: [
      column("interface_name", t("Interface")),
      column("ip_address", t("IP Address")),
      column("hostname", t("Hostname"), {
        formatter: "hostname",
        sortable: "false",
      }),
      column("ether_address", t("MAC Address")),
      column("organization_name", t("Organization")),
      column("first_seen", t("First Seen"), { visible: "false" }),
      column("last_seen", t("Last Seen"), { formatter: "isodatetime" }),
    ],
  };
}

function Settings({
  form,
  hidden,
  onApplied,
}: {
  form: FormDefinition;
  hidden: { form: boolean; bar: boolean };
  onApplied: () => void;
}) {
  const t = useTranslations();
  const general = useModelForm(
    form,
    "/api/hostdiscovery/settings/get",
    "/api/hostdiscovery/settings/set",
  );
  const [applying, setApplying] = useState(false);
  const [failure, setFailure] = useState<string>();
  const apply = async () => {
    setApplying(true);
    setFailure(undefined);
    try {
      if (!(await general.save())) return;
      await call<unknown>("POST", "/api/hostdiscovery/service/reconfigure", {});
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setApplying(false);
      onApplied();
    }
  };
  return (
    <>
      <Paper variant="outlined" sx={{ p: 2 }} hidden={hidden.form}>
        <Stack spacing={3}>{general.body}</Stack>
      </Paper>
      {!hidden.bar && (
        <Stack spacing={1}>
          {failure && <Alert severity="error">{failure}</Alert>}
          <Box>
            <Button
              variant="contained"
              disabled={applying || general.busy}
              onClick={() => void apply()}
              endIcon={applying ? <CircularProgress size={16} /> : undefined}
            >
              {t("Apply")}
            </Button>
          </Box>
        </Stack>
      )}
    </>
  );
}

export function HostdiscoverySettings({ tab }: { tab: string }) {
  const t = useTranslations();
  const named = TABS.indexOf(tab);
  const [shown, setShown] = useState(named === -1 ? 0 : named);
  const [applied, setApplied] = useState(0);
  const [searched, setSearched] = useState(shown === 1 ? 1 : 0);
  const form = useForm("OPNsense", "Hostdiscovery", "general");
  // Each address's name: null while looked up, "" for none.
  const [hostnames, setHostnames] = useState<Record<string, string | null>>({});
  const asked = useRef(new Set<string>());
  const resolve = (rows: Row[]) => {
    const pending: string[] = [];
    for (const row of rows) {
      const address = shownValue(row, "ip_address");
      if (address && !asked.current.has(address)) {
        asked.current.add(address);
        pending.push(address);
      }
    }
    if (pending.length === 0) return;
    setHostnames((current) => {
      const next = { ...current };
      for (const address of pending) next[address] = null;
      return next;
    });
    for (let at = 0; at < pending.length; at += 50) {
      const batch = pending.slice(at, at + 50);
      const query = batch
        .map((address) => `address[]=${encodeURIComponent(address)}`)
        .join("&");
      const settle = (found: Record<string, unknown> | null) =>
        setHostnames((current) => {
          const next = { ...current };
          for (const address of batch) {
            const name = found?.[address];
            next[address] =
              typeof name === "string" && name !== address ? name : "";
          }
          return next;
        });
      call<Record<string, unknown> | null>(
        "GET",
        `/api/diagnostics/dns/reverse_lookup?${query}`,
      ).then(settle, () => settle(null));
    }
  };
  const show = (next: number) => {
    setShown(next);
    window.history.pushState(null, "", `#${TABS[next] ?? ""}`);
    if (next === 1) setSearched((count) => count + 1);
  };
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="hostdiscovery" refresh={applied} />
      </Stack>
      <Tabs value={shown} onChange={(_, next: number) => show(next)}>
        <Tab label={t("Settings")} />
        <Tab label={t("Discovered Hosts")} />
      </Tabs>
      {form instanceof Error && <Alert severity="error">{form.message}</Alert>}
      {!form ? (
        <LinearProgress />
      ) : (
        !(form instanceof Error) && (
          <Settings
            form={form}
            hidden={{ form: shown !== 0, bar: shown === 1 }}
            onApplied={() => setApplied((count) => count + 1)}
          />
        )
      )}
      {searched > 0 && (
        <Box hidden={shown !== 1}>
          <ModelGrid
            grid={hostsGrid(t)}
            reload={searched}
            requestHandler={lastSeenFirst}
            endpoints={{ search: "/api/hostdiscovery/service/search", get: "" }}
            onResult={(answer) => resolve(answer.rows)}
            formatters={{
              hostname: (row) => {
                const name = hostnames[shownValue(row, "ip_address")];
                return name === null ? (
                  <CircularProgress size={14} aria-label={t("Loading")} />
                ) : (
                  (name ?? "")
                );
              },
            }}
          />
        </Box>
      )}
    </Stack>
  );
}
