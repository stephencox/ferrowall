// views/OPNsense/Interface/assignment.volt: Interfaces: Assignments, the assignments grid
// over the dialogAssignment form, with Apply (`interfaces/assignment/reconfigure`). Its
// `statusformatter` draws the row's `icon` classes, the device's plug in its state's colour.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import PowerIcon from "@mui/icons-material/Power";
import { useForm, useFormGrid } from "../../forms/useForm";
import type { GridColumn } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { plugColour } from "../routing/configuration";

const API = "/api/interfaces/assignment/";

const formatters = {
  statusformatter: (row: Row, column: GridColumn) => {
    const classes = shownValue(row, column["column-id"]);
    return classes.includes("fa-plug") ? (
      <PowerIcon fontSize="small" color={plugColour(classes)} />
    ) : null;
  },
};

export function InterfaceAssignment() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Interfaces", "dialogAssignment");
  const grid = useFormGrid(
    "OPNsense",
    "Interfaces",
    "dialogAssignment",
    "dialogAssignment",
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
      title={t("Edit Assignment")}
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
