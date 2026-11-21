// views/OPNsense/Diagnostics/arp.volt: Interfaces: Diagnostics: ARP Table. Each device's
// neighbors (`search_arp`), name resolution posted as `resolve` (`yes` or `no`), and Flush,
// asked first, then the table again.
import DeleteIcon from "@mui/icons-material/Delete";
import RefreshIcon from "@mui/icons-material/Refresh";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControlLabel from "@mui/material/FormControlLabel";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { useState } from "react";
import { call } from "../../api";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/diagnostics/interface/";

/** The neighbor columns, ARP's with the hostname too (ndp.volt has the same others). */
export function neighborGrid(
  t: (text: string) => string,
  address: string,
  hostname: boolean,
): FormGrid {
  const column = (id: string, label: string, identifier = false) => ({
    "column-id": id,
    label,
    type: "string",
    visible: "true",
    sortable: "true",
    identifier: identifier ? "true" : "false",
  });
  return {
    edit_dialog_id: "",
    table_id: hostname ? "grid-arp" : "grid-ndp",
    fields: [
      column("ip", address, true),
      column("mac", t("MAC"), true),
      column("manufacturer", t("Manufacturer")),
      column("intf", t("Interface")),
      column("intf_description", t("Interface name")),
      ...(hostname ? [column("hostname", t("Hostname"))] : []),
    ],
  };
}

export function DiagnosticsArp() {
  const t = useTranslations();
  const [resolve, setResolve] = useState(false);
  const [reload, setReload] = useState(0);
  const [asking, setAsking] = useState(false);
  const again = () => setReload((count) => count + 1);
  return (
    <Stack spacing={2}>
      <ModelGrid
        grid={neighborGrid(t, t("IP"), true)}
        select={false}
        reload={reload}
        requestHandler={(request) => ({
          ...request,
          resolve: resolve ? "yes" : "no",
        })}
        endpoints={{ search: `${API}search_arp/`, get: "" }}
      />
      <Typography variant="body2">
        {t("NOTE: Local IPv6 peers use NDP instead of ARP.")}
      </Typography>
      <Stack direction="row" spacing={2} sx={{ alignItems: "center" }}>
        <FormControlLabel
          control={
            <Checkbox
              checked={resolve}
              onChange={(event) => {
                setResolve(event.target.checked);
                again();
              }}
            />
          }
          label={<strong>{t("Name resolution")}</strong>}
        />
        <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }}>
          {t(
            "Enable this to attempt to resolve names when displaying the tables. By enabling name resolution, the query may take longer.",
          )}
        </Typography>
        <Button
          variant="outlined"
          endIcon={<DeleteIcon />}
          onClick={() => setAsking(true)}
        >
          {t("Flush")}
        </Button>
        <Button variant="outlined" endIcon={<RefreshIcon />} onClick={again}>
          {t("Refresh")}
        </Button>
      </Stack>
      <Dialog open={asking} onClose={() => setAsking(false)}>
        <DialogTitle>{t("Flush ARP Table")}</DialogTitle>
        <DialogContent>
          {t(
            "Flush the ARP cache manually, in case your ARP cache contains invalid data.",
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAsking(false)}>{t("Close")}</Button>
          <Button
            color="error"
            onClick={() => {
              void call("POST", `${API}flush_arp`, {}).finally(again);
            }}
          >
            {t("Flush ARP Table")}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
