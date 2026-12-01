// views/OPNsense/IPsec/vti.volt: VPN: IPsec: Virtual Tunnel Interfaces, the grid over
// dialogVTI with Apply (`ipsec/service/reconfigure`) and the service widget. A legacy
// tunnel's VTI (keyed `ipsec<reqid>`, not by a uuid) has no commands, as the volt's own
// `commands` formatter gives none to a key without a dash.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid, type Command } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";

const API = "/api/ipsec/vti/";

const commands = (row: Row): Command[] =>
  typeof row.uuid === "string" && row.uuid.includes("-")
    ? ["edit", "copy", "delete"]
    : [];

export function IpsecVti() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "IPsec", "dialogVTI");
  const grid = useFormGrid("OPNsense", "IPsec", "dialogVTI", "dialogVTI");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="ipsec" />
      </Stack>
      <ModelGrid
        grid={grid}
        dialog={dialog}
        title={t("Edit VirtualTunnelInterface")}
        commands={commands}
        endpoints={{
          search: `${API}search/`,
          get: `${API}get/`,
          add: `${API}add/`,
          set: `${API}set/`,
          del: `${API}del/`,
          toggle: `${API}toggle/`,
        }}
        apply="/api/ipsec/service/reconfigure"
      />
    </Stack>
  );
}
