// views/OPNsense/Diagnostics/vip.volt: Virtual IPs: Status. The Addresses tab: each CARP
// address with its state (`diagnostics/interface/get_vip_status`, filtered by type, CARP at
// first), and from the same answer whether CARP is allowed, the persistent maintenance mode
// and the demotion level, with their buttons (`carp_status/<action>`, the grid searched
// again after). The pfSync nodes tab: `get_pfsync_nodes`.
import CheckIcon from "@mui/icons-material/Check";
import CloseIcon from "@mui/icons-material/Close";
import InfoIcon from "@mui/icons-material/Info";
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import FormControl from "@mui/material/FormControl";
import InputLabel from "@mui/material/InputLabel";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import Tabs from "@mui/material/Tabs";
import { useCallback, useState, type ChangeEvent } from "react";
import { call } from "../../api";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row, SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
} from "../../table/stack";

const API = "/api/diagnostics/interface/";

interface Carp {
  demotion?: string;
  allow?: string;
  maintenancemode?: boolean | string;
  status_msg?: string;
}

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

function grid(
  id: string,
  columns: [string, string, Record<string, string>?][],
): FormGrid {
  return {
    edit_dialog_id: "",
    table_id: id,
    fields: columns.map(([column, label, extra]) => ({
      "column-id": column,
      label,
      type: "string",
      visible: "true",
      sortable: "true",
      identifier: "false",
      ...extra,
    })),
  };
}

/** `status`: the state's icon, then its text. */
function status(row: Row) {
  const icon =
    row.status === "MASTER" ? (
      <PlayArrowIcon fontSize="small" color="success" />
    ) : row.status === "BACKUP" ? (
      <PlayArrowIcon fontSize="small" sx={{ color: "text.disabled" }} />
    ) : row.status === "DISABLED" ? (
      <CloseIcon fontSize="small" color="error" />
    ) : (
      <InfoIcon fontSize="small" />
    );
  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
      {icon}
      <span>{text(row.status_txt)}</span>
    </Stack>
  );
}

function Action({
  endpoint,
  label,
  onDone,
}: {
  endpoint: string;
  label: string;
  onDone: () => void;
}) {
  const [busy, setBusy] = useState(false);
  return (
    <Button
      variant="contained"
      disabled={busy}
      endIcon={busy ? <CircularProgress size={16} /> : undefined}
      onClick={() => {
        setBusy(true);
        void call("POST", `${API}${endpoint}`, {}).finally(() => {
          setBusy(false);
          onDone();
        });
      }}
    >
      <b>{label}</b>
    </Button>
  );
}

export function DiagnosticsVip() {
  const t = useTranslations();
  const [shown, setShown] = useState(0);
  const [modes, setModes] = useState<string[]>(["carp"]);
  const [carp, setCarp] = useState<Carp>();
  // One handler while the modes stay: a new one is a new search, and each answer sets `carp`.
  const withModes = useCallback(
    (request: SearchRequest) =>
      modes.length > 0 ? { ...request, mode: modes } : { ...request },
    [modes],
  );
  const [reload, setReload] = useState(0);
  const again = () => setReload((count) => count + 1);
  const maintenance =
    carp?.maintenancemode === true || carp?.maintenancemode === "1";
  const filter = (
    <FormControl size="small" sx={{ minWidth: 200 }}>
      <InputLabel shrink htmlFor="mode_filter">
        {t("Filter type")}
      </InputLabel>
      <NativeSelect
        value={modes}
        onChange={(event: ChangeEvent<HTMLSelectElement>) =>
          setModes(
            [...event.target.selectedOptions].map((option) => option.value),
          )
        }
        input={<OutlinedInput label={t("Filter type")} notched />}
        inputProps={{ id: "mode_filter", multiple: true }}
      >
        <option value="ipalias">{t("IP Alias")}</option>
        <option value="carp">{t("CARP")}</option>
      </NativeSelect>
    </FormControl>
  );
  return (
    <Stack spacing={2}>
      <Tabs value={shown} onChange={(_, next: number) => setShown(next)}>
        <Tab label={t("Addresses")} />
        <Tab label={t("pfSync nodes")} />
      </Tabs>
      <Box hidden={shown !== 0}>
        <Stack spacing={2}>
          {carp?.status_msg && (
            <Alert severity="warning">
              {new DOMParser().parseFromString(carp.status_msg, "text/html")
                .body.textContent ?? ""}
            </Alert>
          )}
          <ModelGrid
            key={modes.join(",")}
            grid={grid("grid-vips", [
              ["interface", t("Interface")],
              ["vhid", t("VHID"), { formatter: "vhid" }],
              ["subnet", t("Address"), { identifier: "true" }],
              ["status", t("Status"), { formatter: "status" }],
            ])}
            reload={reload}
            actions={filter}
            // Only a fresh answer's CARP state: its buttons act on it, and stock's
            // maintenance is a flip (carp_set_status.php), so a kept answer, which may be
            // hours old, would label it the wrong way round. Until then, and after a
            // failed search, the panel shows "-" and no buttons.
            onResult={(answer, { kept }) => {
              if (
                !kept &&
                typeof answer.carp === "object" &&
                answer.carp !== null
              )
                setCarp(answer.carp);
            }}
            requestHandler={withModes}
            formatters={{ vhid: (row) => text(row.vhid_txt), status }}
            endpoints={{ search: `${API}get_vip_status`, get: "" }}
          />
          <Table sx={STACKED_TABLE} size="small">
            <TableBody sx={STACKED_BODY}>
              <TableRow sx={STACKED_ROW}>
                <TableCell sx={stackedLabel("200px")}>
                  {t("Carp allowed")}
                </TableCell>
                <TableCell
                  sx={{
                    display: { xs: "block", md: "table-cell" },
                    height: { xs: "auto", md: 36 },
                    width: { xs: "auto", md: 50 },
                  }}
                >
                  {!carp ? (
                    "-"
                  ) : carp.allow === "0" ? (
                    <CloseIcon fontSize="small" />
                  ) : (
                    <CheckIcon fontSize="small" />
                  )}
                </TableCell>
                <TableCell sx={STACKED_CELL}>
                  {carp &&
                    (carp.allow === "0" ? (
                      <Action
                        endpoint="carp_status/enable"
                        label={t("Enable CARP")}
                        onDone={again}
                      />
                    ) : (
                      <Action
                        endpoint="carp_status/disable"
                        label={t("Temporarily Disable CARP")}
                        onDone={again}
                      />
                    ))}
                </TableCell>
              </TableRow>
              <TableRow sx={STACKED_ROW}>
                <TableCell sx={stackedLabel()}>
                  {t("Persistent maintenance mode")}
                </TableCell>
                <TableCell sx={STACKED_CELL}>
                  {!carp ? (
                    "-"
                  ) : maintenance ? (
                    <CheckIcon fontSize="small" />
                  ) : (
                    ""
                  )}
                </TableCell>
                <TableCell sx={STACKED_CELL}>
                  {carp && (
                    <Action
                      endpoint="carp_status/maintenance"
                      label={
                        maintenance
                          ? t("Leave Persistent CARP Maintenance Mode")
                          : t("Enter Persistent CARP Maintenance Mode")
                      }
                      onDone={again}
                    />
                  )}
                </TableCell>
              </TableRow>
              <TableRow sx={STACKED_ROW}>
                <TableCell sx={stackedLabel()}>
                  {t("Current CARP demotion level")}
                </TableCell>
                <TableCell sx={STACKED_CELL}>
                  {carp ? text(carp.demotion) : "-"}
                </TableCell>
              </TableRow>
            </TableBody>
          </Table>
        </Stack>
      </Box>
      <Box hidden={shown !== 1}>
        <ModelGrid
          grid={grid("grid-pfsyncnodes", [
            ["creatorid", t("Hostid")],
            ["this", t("This node"), { type: "boolean", formatter: "boolean" }],
          ])}
          endpoints={{ search: `${API}get_pfsync_nodes`, get: "" }}
        />
      </Box>
    </Stack>
  );
}
