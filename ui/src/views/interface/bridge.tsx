// views/OPNsense/Interface/bridge.volt: Interfaces: Devices: Bridge, the grid over the
// dialogBridge form, with Apply (`interfaces/bridge_settings/reconfigure`).
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/interfaces/bridge_settings/";

export function InterfaceBridge() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Interfaces", "dialogBridge");
  const grid = useFormGrid(
    "OPNsense",
    "Interfaces",
    "dialogBridge",
    "dialogBridge",
  );
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  return (
    <ModelGrid
      grid={grid}
      dialog={dialog}
      title={t("Edit Bridge")}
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
