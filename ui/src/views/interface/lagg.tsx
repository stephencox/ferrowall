// views/OPNsense/Interface/lagg.volt: Interfaces: Devices: LAGG, the LAGG grid over the
// dialogLagg form, with Apply (`interfaces/lagg_settings/reconfigure`); the dialog shows the
// rows of the chosen protocol (`.proto_<proto>`). The view's `members` formatter isn't
// ported: no column of dialogLagg names it, so the stock grid never uses it.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { byAction } from "../trust/shared";

const API = "/api/interfaces/lagg_settings/";

const shown = byAction("lagg.proto", "proto");

export function InterfaceLagg() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Interfaces", "dialogLagg");
  const grid = useFormGrid(
    "OPNsense",
    "Interfaces",
    "dialogLagg",
    "dialogLagg",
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
      title={t("Edit Lagg")}
      apply={`${API}reconfigure`}
      shown={shown}
      endpoints={{
        search: `${API}search_item`,
        get: `${API}get_item/`,
        set: `${API}set_item/`,
        add: `${API}add_item/`,
        del: `${API}del_item/`,
      }}
    />
  );
}
