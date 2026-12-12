// Which of a grid's columns a phone's card shows where: a title, a status beside it, and the
// rest on a line of their own. Stock has no phone layout; its grid scrolls sideways.
import type { GridColumn } from "../forms/types";

export interface CardLayout {
  title: GridColumn | undefined;
  status: GridColumn | undefined;
  rest: GridColumn[];
}

/** Columns drawn as an icon or a control, which make no title. */
const ICONS = ["commands", "rowtoggle", "statusled", "boolean"];
/** The status columns, the first found of each in this order. */
const STATUS = ["rowtoggle", "statusled", "boolean"];

/** The card's parts from the shown `columns`; a page's `pick` wins when it names one. */
export function cardLayout(
  columns: GridColumn[],
  pick?: { title?: string; status?: string },
): CardLayout {
  const named = (id: string | undefined) =>
    columns.find((column) => column["column-id"] === id);
  const title =
    named(pick?.title) ??
    named("description") ??
    columns.find((column) => !column.formatter) ??
    columns.find((column) => !ICONS.includes(column.formatter ?? ""));
  const status =
    named(pick?.status) ??
    STATUS.map((formatter) =>
      columns.find((column) => column.formatter === formatter),
    ).find((column) => column !== undefined);
  const rest = columns.filter(
    (column) =>
      column !== title && column !== status && column.formatter !== "commands",
  );
  return { title, status, rest };
}
