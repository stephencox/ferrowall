// views/OPNsense/Interface/gif.volt: Interfaces: Devices: GIF, the grid over the
// dialogGif form, with Apply (`interfaces/gif_settings/reconfigure`). The view's
// `replaceInputWithSelector()` over `.net_selector` matches nothing (dialog rows don't carry
// their style as a class), so the local address stays a text field, as here; the page still
// asks `get_if_options` for it on load.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import { useEffect } from "react";
import { call } from "../../api";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/interfaces/gif_settings/";

export function InterfaceGif() {
  const t = useTranslations();
  useEffect(() => {
    // The answer would feed the selector that finds no field; asked, as the stock page does.
    call("GET", `${API}get_if_options`).catch(() => undefined);
  }, []);
  const dialog = useForm("OPNsense", "Interfaces", "dialogGif");
  const grid = useFormGrid("OPNsense", "Interfaces", "dialogGif", "dialogGif");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  return (
    <ModelGrid
      grid={grid}
      dialog={dialog}
      title={t("Edit Gif")}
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
