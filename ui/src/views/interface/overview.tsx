// views/OPNsense/Interface/overview.volt: Interfaces: Overview, every device as
// `interfaces/overview/interfaces_info` lists it, with its commands: Reload (for a dynamic
// link type), Settings, Firewall Rules and Details (`get_interface`, in a dialog), and the
// export button beside the grid's own.
import CloudDownloadIcon from "@mui/icons-material/CloudDownload";
import LocalFireDepartmentIcon from "@mui/icons-material/LocalFireDepartment";
import RefreshIcon from "@mui/icons-material/Refresh";
import SearchIcon from "@mui/icons-material/Search";
import SettingsIcon from "@mui/icons-material/Settings";
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import IconButton from "@mui/material/IconButton";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import Tooltip from "@mui/material/Tooltip";
import { useState, type ReactNode } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import type { FormGrid, GridColumn } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { usePhone } from "../../phone";
import {
  addresses,
  detail,
  Expand,
  gateways,
  iface,
  status,
  text,
  vlan,
} from "./overview_cells";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
} from "../../table/stack";

const API = "/api/interfaces/overview/";

/** The link types an interface's client can be reloaded for. */
const DYNAMIC = ["dhcp", "pppoe", "pptp", "l2tp", "ppp"];

function overviewGrid(t: (text: string) => string): FormGrid {
  const column = (
    id: string,
    label: string,
    formatter?: string,
    extra: Partial<GridColumn> = {},
  ): GridColumn => ({
    "column-id": id,
    label,
    type: "string",
    visible: "true",
    sortable: "true",
    identifier: "false",
    ...(formatter ? { formatter } : {}),
    ...extra,
  });
  return {
    edit_dialog_id: "",
    table_id: "grid-overview",
    fields: [
      column("status", t("Status"), "status", { width: "5em" }),
      column("description", t("Interface"), "interface"),
      column("device", t("Device"), undefined, {
        identifier: "true",
        width: "5em",
      }),
      column("vlan_tag", t("VLAN"), "vlan", { width: "3em" }),
      column("link_type", t("IPv4 Link Type")),
      column("ipv4", t("IPv4 Addresses"), "ipv4"),
      column("link_typev6", t("IPv6 Link Type")),
      column("ipv6", t("IPv6 Addresses"), "ipv6"),
      column("gateways", t("Gateway"), "gateways"),
      column("routes", t("Routes"), "expand"),
      column("commands", t("Commands"), "commands", {
        sortable: "false",
        width: "125",
      }),
    ],
  };
}

type Detail = Record<string, { value: unknown; translation?: string }>;

function Command({
  label,
  icon,
  onClick,
}: {
  label: string;
  icon: ReactNode;
  onClick: () => void | Promise<void>;
}) {
  const [busy, setBusy] = useState(false);
  return (
    <Tooltip title={label}>
      <IconButton
        size="small"
        aria-label={label}
        disabled={busy}
        onClick={() => {
          setBusy(true);
          void Promise.resolve(onClick()).finally(() => setBusy(false));
        }}
      >
        {busy ? <CircularProgress size={16} /> : icon}
      </IconButton>
    </Tooltip>
  );
}

export function InterfaceOverview() {
  const t = useTranslations();
  const phone = usePhone();
  const [reload, setReload] = useState(0);
  const [details, setDetails] = useState<Detail>();
  const [failure, setFailure] = useState<string>();

  const rowCommands = (row: Row) => {
    const config = row.config as Record<string, unknown> | undefined;
    const identifier = text(row.identifier);
    return (
      <>
        {DYNAMIC.includes(text(row.link_type)) && (
          <Command
            label={t("Reload")}
            icon={<RefreshIcon fontSize="small" />}
            onClick={async () => {
              await call("POST", `${API}reload_interface/${identifier}`, {});
              // "delay slightly to allow the interface to come up"
              await new Promise((resolve) => setTimeout(resolve, 1000));
              setReload((count) => count + 1);
            }}
          />
        )}
        {identifier && config && !config.internal_dynamic && (
          <Command
            label={t("Settings")}
            icon={<SettingsIcon fontSize="small" />}
            onClick={() =>
              window.location.assign(`/interfaces.php?if=${identifier}`)
            }
          />
        )}
        {identifier && Boolean(row.enabled) && (
          <Command
            label={t("Firewall Rules")}
            icon={<LocalFireDepartmentIcon fontSize="small" />}
            onClick={() =>
              window.location.assign(
                `/ui/firewall/filter/#interface=${identifier}`,
              )
            }
          />
        )}
        <Command
          label={t("Details")}
          icon={<SearchIcon fontSize="small" />}
          onClick={async () => {
            try {
              const found = await call<{ message?: Detail | string }>(
                "GET",
                `${API}get_interface/${text(row.device)}`,
              );
              if (typeof found.message === "object") setDetails(found.message);
            } catch (error: unknown) {
              setFailure(describe(error));
            }
          }}
        />
      </>
    );
  };

  const rows = details
    ? Object.entries(details).flatMap(([key, entry]) => {
        const shown = detail(key, entry.value);
        return shown === undefined
          ? []
          : [{ key, label: entry.translation ?? key, shown }];
      })
    : [];
  return (
    <>
      {failure && <Alert severity="error">{failure}</Alert>}
      <ModelGrid
        grid={overviewGrid(t)}
        select={false}
        reload={reload}
        commands={() => []}
        rowCommands={rowCommands}
        formatters={{
          status,
          interface: iface,
          vlan,
          ipv4: addresses("ipv4"),
          ipv6: addresses("ipv6"),
          gateways,
          expand: (row, column) => <Expand value={row[column["column-id"]]} />,
        }}
        actions={
          <Tooltip title={t("Download overview (json)")}>
            <Button
              variant="outlined"
              aria-label={t("Download overview (json)")}
              onClick={() => window.location.assign(`${API}export`)}
            >
              <CloudDownloadIcon fontSize="small" />
            </Button>
          </Tooltip>
        }
        endpoints={{ search: `${API}interfaces_info`, get: "" }}
      />
      <Dialog
        fullScreen={phone}
        open={details !== undefined}
        onClose={() => setDetails(undefined)}
        maxWidth="md"
      >
        <DialogTitle>{text(details?.description?.value)}</DialogTitle>
        <DialogContent sx={phone ? undefined : { maxHeight: "60vh" }}>
          <Table sx={STACKED_TABLE} size="small">
            <TableBody sx={STACKED_BODY}>
              {rows.map(({ key, label, shown }) => (
                <TableRow key={key} sx={STACKED_ROW}>
                  <TableCell sx={stackedLabel()}>{label}</TableCell>
                  <TableCell sx={STACKED_CELL}>{shown}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDetails(undefined)}>{t("Close")}</Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
