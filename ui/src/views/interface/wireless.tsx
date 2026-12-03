// views/OPNsense/Interface/wireless.volt (26.7.10): Interfaces: Wireless, the grid over the
// dialogWireless form (the clones of the wtap/wlan radios, replacing the legacy wireless pages),
// with Apply (`interfaces/wireless_settings/reconfigure`).
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/interfaces/wireless_settings/";

export function InterfaceWireless() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Interfaces", "dialogWireless");
  const grid = useFormGrid(
    "OPNsense",
    "Interfaces",
    "dialogWireless",
    "dialogWireless",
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
      title={t("Edit Wireless")}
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
