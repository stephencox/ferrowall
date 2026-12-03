// views/OPNsense/Interface/tap.volt (26.7.10): Interfaces: Devices: TAP, the grid over the
// dialogTap form (the device name, `tap0<deviceId>`, drawn as the model sets it), with
// Apply (`interfaces/tap_settings/reconfigure`).
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/interfaces/tap_settings/";

export function InterfaceTap() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Interfaces", "dialogTap");
  const grid = useFormGrid("OPNsense", "Interfaces", "dialogTap", "dialogTap");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  return (
    <ModelGrid
      grid={grid}
      dialog={dialog}
      title={t("Edit TAP")}
      apply={`${API}reconfigure`}
      endpoints={{
        search: `${API}search_item/`,
        get: `${API}get_item/`,
        set: `${API}set_item/`,
        add: `${API}add_item/`,
        del: `${API}del_item/`,
      }}
    />
  );
}
