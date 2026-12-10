// views/OPNsense/Unbound/overrides.volt: Services: Unbound DNS: Overrides. The host
// overrides' grid (dialogHostOverride; no selection, 7 rows a page), each host's aliases as
// child rows (`_children`, opened from the `tree` column) with their own commands over the
// alias endpoints (dialogHostAlias), Add Alias on a host row (its get carries the host),
// the Value column as `mxformatter` writes it, CSV import and export, and Apply
// (`service/reconfigure`).
import AddIcon from "@mui/icons-material/Add";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { useState } from "react";
import type { Shown } from "../../forms/FormBody";
import { useForm, useFormGrid } from "../../forms/useForm";
import { CsvImportDialog } from "../../grid/CsvImportDialog";
import { ModelGrid, type Override } from "../../grid/ModelGrid";
import { shownValue, type Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";

const API = "/api/unbound/settings/";

const HOSTS = {
  search: `${API}search_host_override/`,
  get: `${API}get_host_override/`,
  set: `${API}set_host_override/`,
  add: `${API}add_host_override/`,
  del: `${API}del_host_override/`,
  toggle: `${API}toggle_host_override/`,
};

const ALIASES = {
  search: `${API}search_host_alias/`,
  get: `${API}get_host_alias/`,
  set: `${API}set_host_alias/`,
  add: `${API}add_host_alias/`,
  del: `${API}del_host_alias/`,
  toggle: `${API}toggle_host_alias/`,
};

/** `mxformatter`: an MX host with its priority, else the address. */
export function shownServer(row: Row): string {
  const mx = shownValue(row, "mx");
  return mx.length > 0
    ? `${mx} (prio ${shownValue(row, "mxprio")})`
    : shownValue(row, "server");
}

/** The dialog's fields by record type, as the volt's `host.rr` change handler hides them. */
const HIDDEN: Record<string, string[]> = {
  A: ["host.txtdata", "host.mx", "host.mxprio"],
  AAAA: ["host.txtdata", "host.mx", "host.mxprio"],
  MX: ["host.txtdata", "host.server", "host.addptr"],
  TXT: ["host.server", "host.mx", "host.mxprio", "host.addptr"],
};

const byType: Shown = (field, values) => {
  if (!("id" in field)) return true;
  const rr = values["host.rr"];
  const chosen = String(Array.isArray(rr) ? rr[0] : (rr ?? ""));
  return !(HIDDEN[chosen] ?? []).includes(field.id);
};

export function UnboundOverrides() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Unbound", "dialogHostOverride");
  const grid = useFormGrid(
    "OPNsense",
    "Unbound",
    "dialogHostOverride",
    "dialogHostOverride",
  );
  const aliasDialog = useForm("OPNsense", "Unbound", "dialogHostAlias");
  const [importing, setImporting] = useState(false);
  const [reload, setReload] = useState(0);
  const failed = [dialog, grid, aliasDialog].find(
    (found) => found instanceof Error,
  );
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (
    !dialog ||
    !grid ||
    !aliasDialog ||
    dialog instanceof Error ||
    grid instanceof Error ||
    aliasDialog instanceof Error
  )
    return <LinearProgress />;
  const alias = (host?: string): Override => ({
    endpoints: ALIASES,
    dialog: aliasDialog,
    title: t("Edit Host Override Alias"),
    // The page's requestHandler: Add Alias names its host.
    getQuery: host ? `host=${encodeURIComponent(host)}` : undefined,
  });
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="unbound" refresh={reload} />
      </Stack>
      <ModelGrid
        grid={grid}
        dialog={dialog}
        title={t("Edit Host Override")}
        shown={byType}
        endpoints={HOSTS}
        apply="/api/unbound/service/reconfigure"
        onApplied={() => setReload((count) => count + 1)}
        reload={reload}
        select={false}
        rowCounts={[7, 20, 50, 100, 200, 500, -1]}
        childRows={(row) => (row._children as Row[] | undefined) ?? []}
        override={(row) => (row.isAlias ? alias() : undefined)}
        formatters={{ mxformatter: (row) => shownServer(row) }}
        rowCommands={(row, add) =>
          !row.isAlias && (
            <IconButton
              size="small"
              aria-label={t("Add Alias")}
              title={t("Add Alias")}
              onClick={() => add(alias(shownValue(row, "uuid")))}
            >
              <AddIcon fontSize="small" />
            </IconButton>
          )
        }
        actions={
          <>
            <Button size="small" onClick={() => setImporting(true)}>
              {t("Import csv")}
            </Button>
            <Button
              size="small"
              component="a"
              href={`${API}download_host_overrides`}
              target="_blank"
            >
              {t("Export as csv")}
            </Button>
          </>
        }
      />
      <Box>
        <Typography variant="body2">
          {t(
            "Entries in this section override individual results from the forwarders.",
          )}{" "}
          {t(
            "Use these for changing DNS results or for adding custom DNS records.",
          )}{" "}
          {t(
            "Keep in mind that all resource record types (i.e. A, AAAA, MX, etc. records) of a specified host below are being overwritten.",
          )}
        </Typography>
      </Box>
      <CsvImportDialog
        open={importing}
        title={t("Import host overrides")}
        endpoint={`${API}upload_host_overrides`}
        onClose={() => setImporting(false)}
        onDone={() => setReload((count) => count + 1)}
      />
    </Stack>
  );
}
