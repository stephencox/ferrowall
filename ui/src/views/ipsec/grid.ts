// The IPsec pages' grids drawn from their volts' own columns (`<th data-column-id=…>`),
// for the grids that have no form of their own.
import type { FormGrid } from "../../forms/types";

/** A column: its id, its label, and its other `data-*` attributes. */
export type Column = [
  id: string,
  label: string,
  extra?: Record<string, string>,
];

export function gridOf(id: string, columns: Column[]): FormGrid {
  return {
    edit_dialog_id: "",
    table_id: id,
    fields: columns.map(([column, label, extra]) => ({
      "column-id": column,
      label,
      type: "string",
      visible: "true",
      sortable: "true",
      identifier: "false",
      ...extra,
    })),
  };
}

/** A value as the volts' formatters print it: text or a number, else nothing. */
export const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";
