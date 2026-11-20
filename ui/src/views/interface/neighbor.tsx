// views/OPNsense/Interface/neighbor.volt: Neighbors: Static Assignments, the neighbor grid
// over the dialogNeighbor form with Apply (`interfaces/neighbor_settings/reconfigure`). The
// view adds an Origin column after the uuid, and only a manual neighbor can be edited,
// copied or deleted.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import type { FormGrid } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/interfaces/neighbor_settings/";

/** The grid with the view's Origin column after the uuid. */
function withOrigin(grid: FormGrid, label: string): FormGrid {
  const at = grid.fields.findIndex((column) => column["column-id"] === "uuid");
  const origin = {
    "column-id": "origin",
    label,
    type: "string",
    visible: "true",
    sortable: "true",
    identifier: "false",
  };
  const fields = [...grid.fields];
  fields.splice(at + 1, 0, origin);
  return { ...grid, fields };
}

export function InterfaceNeighbor() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Interfaces", "dialogNeighbor");
  const grid = useFormGrid(
    "OPNsense",
    "Interfaces",
    "dialogNeighbor",
    "dialogNeighbor",
  );
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  return (
    <ModelGrid
      grid={withOrigin(grid, t("Origin"))}
      dialog={dialog}
      title={t("Edit Neighbor")}
      apply={`${API}reconfigure`}
      // "exclude buttons for internal (dynamic) neighbors"
      commands={(row) =>
        row.origin === "manual" ? ["edit", "copy", "delete"] : []
      }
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
