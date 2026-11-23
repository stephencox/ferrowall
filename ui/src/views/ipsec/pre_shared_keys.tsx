// views/OPNsense/IPsec/pre_shared_keys.volt: VPN: IPsec: Pre-Shared Keys, the keys grid over
// dialogPSK, with Apply (`ipsec/service/reconfigure`) and the service widget.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { ServiceControl } from "../../service/ServiceControl";
import { useTranslations } from "../../i18n";

const API = "/api/ipsec/pre_shared_keys/";

export function IpsecPreSharedKeys() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "IPsec", "dialogPSK");
  const grid = useFormGrid("OPNsense", "IPsec", "dialogPSK", "dialogPSK");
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
        title={t("Edit pre-shared-key")}
        endpoints={{
          search: `${API}search_item/`,
          get: `${API}get_item/`,
          add: `${API}add_item/`,
          set: `${API}set_item/`,
          del: `${API}del_item/`,
        }}
        apply="/api/ipsec/service/reconfigure"
      />
    </Stack>
  );
}
