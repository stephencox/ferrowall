// Tabulator's `groupBy` as the Kea grids use it: a heading row before each run of rows
// sharing a value, the groups in the order their first rows come.
import LanIcon from "@mui/icons-material/Lan";
import Chip from "@mui/material/Chip";
import Stack from "@mui/material/Stack";
import type { ReactNode } from "react";
import { shownValue, type Row } from "../../grid/search";

const GROUP = "__group";

/** The rows with a heading row for each value of `column` (`%column` when the row has
 * one, as Tabulator reads the field named): each group's rows together, in first-seen
 * order. */
export function groupedBy(column: string, rows: Row[]): Row[] {
  const groups = new Map<string, Row[]>();
  for (const row of rows) {
    const raw = row[column];
    const value = typeof raw === "string" ? raw : shownValue(row, column);
    groups.set(value, [...(groups.get(value) ?? []), row]);
  }
  return [...groups.entries()].flatMap(([value, members]) => [
    { uuid: `group:${value}`, [GROUP]: value, __count: members.length },
    ...members,
  ]);
}

/** A heading row's markup: the interface icon, the value (or `empty`), with the count when
 * asked for; nothing for an ordinary row. */
export function groupHeading(
  row: Row,
  empty: string,
  counted = false,
): ReactNode | undefined {
  if (!(GROUP in row)) return undefined;
  const value = row[GROUP] as string;
  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
      <LanIcon fontSize="small" color="info" />
      <span>{value || empty}</span>
      {counted && <Chip size="small" label={String(row.__count)} />}
    </Stack>
  );
}
