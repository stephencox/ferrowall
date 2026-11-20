// views/OPNsense/Interface/vxlan.volt: Interfaces: Devices: VXLAN, the grid over the
// dialogVxlan form, with Apply (`interfaces/vxlan_settings/reconfigure`).
// Its `vxlanFormatter` shows the device: the number with `vxlan` before it.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import { useForm, useFormGrid } from "../../forms/useForm";
import type { GridColumn } from "../../forms/types";
import { shownValue, type Row } from "../../grid/search";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/interfaces/vxlan_settings/";

/** `vxlanFormatter`: `"vxlan" + row[column.id]`. */
const formatters = {
  vxlanFormatter: (row: Row, column: GridColumn) =>
    `vxlan${shownValue(row, column["column-id"])}`,
};

export function InterfaceVxlan() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Interfaces", "dialogVxlan");
  const grid = useFormGrid(
    "OPNsense",
    "Interfaces",
    "dialogVxlan",
    "dialogVxlan",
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
      title={t("Edit VxLan")}
      apply={`${API}reconfigure`}
      formatters={formatters}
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
