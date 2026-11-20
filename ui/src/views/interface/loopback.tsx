// views/OPNsense/Interface/loopback.volt: Interfaces: Devices: Loopback, the grid over the
// dialogLoopback form, with Apply (`interfaces/loopback_settings/reconfigure`).
// Its `loFormatter` shows the device: the number with `lo` before it.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import { useForm, useFormGrid } from "../../forms/useForm";
import type { GridColumn } from "../../forms/types";
import { shownValue, type Row } from "../../grid/search";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/interfaces/loopback_settings/";

/** `loFormatter`: `"lo" + row[column.id]`. */
const formatters = {
  loFormatter: (row: Row, column: GridColumn) =>
    `lo${shownValue(row, column["column-id"])}`,
};

export function InterfaceLoopback() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Interfaces", "dialogLoopback");
  const grid = useFormGrid(
    "OPNsense",
    "Interfaces",
    "dialogLoopback",
    "dialogLoopback",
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
      title={t("Edit Loopback")}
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
