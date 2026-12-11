// BaseTableWidget.js's tables: `left` (a header and its value per row, a value of several
// lines listed under its header), `top` (column headers, then rows) and `none` (rows only).
//
// Every row carries a key, an identity from the data that is unique in its table; a row's
// cells, a header's cells and a value's lines are records by key (each column's id or each
// line's identity), drawn in their insertion order. A key must not look like an integer:
// a record lists those first.
import Box from "@mui/material/Box";
import type { ReactNode } from "react";

type Cell = ReactNode;
/** Cells by their column's id (or lines by their identity), in order. */
export type Cells = Record<string, Cell>;
/** A row of a `top` or `none` table. */
export type GridRow = { key: string; cells: Cells };
/** A row of a `left` table: its header, then one value or several lines. */
export type LeftRow =
  | { key: string; head: Cell; value: Cell }
  | { key: string; head: Cell; lines: Cells };

export function TableWidget(
  props:
    | { rows: LeftRow[] }
    | { header: Cells; rows: GridRow[] }
    | { headerless: true; rows: GridRow[] },
) {
  // `none`: stock's flextable, each row a wrapping line, so a cell that doesn't fit moves under
  // the one before it instead of breaking mid-word.
  if ("headerless" in props)
    return (
      <Box role="table" sx={{ fontSize: "0.875rem" }}>
        {props.rows.map((row) => (
          <Box
            role="row"
            key={row.key}
            sx={{
              display: "flex",
              flexWrap: "wrap",
              alignItems: "center",
              columnGap: 1,
              py: 0.5,
            }}
          >
            {Object.entries(row.cells).map(([column, cell]) => (
              <Box
                role="cell"
                key={column}
                sx={{ flexGrow: 1, minWidth: 0, overflowWrap: "break-word" }}
              >
                {cell}
              </Box>
            ))}
          </Box>
        ))}
      </Box>
    );
  if ("header" in props) {
    const header = props.header;
    const columns = Object.keys(header).length;
    return (
      <Box
        role="table"
        sx={{
          display: "grid",
          gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
          columnGap: 1,
          rowGap: 0.5,
          fontSize: "0.875rem",
        }}
      >
        <Box role="row" sx={{ display: "contents", fontWeight: 600 }}>
          {Object.entries(header).map(([column, cell]) => (
            <Box role="columnheader" key={column}>
              {cell}
            </Box>
          ))}
        </Box>
        {props.rows.map((row) => (
          <Box role="row" key={row.key} sx={{ display: "contents" }}>
            {Object.entries(row.cells).map(([column, cell]) => (
              <Box role="cell" key={column} sx={{ overflowWrap: "anywhere" }}>
                {cell}
              </Box>
            ))}
          </Box>
        ))}
      </Box>
    );
  }
  return (
    <Box role="table" sx={{ fontSize: "0.875rem" }}>
      {props.rows.map((row) => (
        <Box
          role="row"
          key={row.key}
          sx={{
            display: "flex",
            flexWrap: "wrap",
            py: 0.5,
            borderBottom: 1,
            borderColor: "divider",
          }}
        >
          <Box
            role="rowheader"
            sx={{ fontWeight: 600, flex: "1 1 50%", minWidth: 120 }}
          >
            {row.head}
          </Box>
          <Box role="cell" sx={{ flex: "1 1 50%", overflowWrap: "anywhere" }}>
            {"lines" in row
              ? Object.entries(row.lines).map(([line, cell]) => (
                  <div key={line}>{cell}</div>
                ))
              : row.value}
          </Box>
        </Box>
      ))}
    </Box>
  );
}
