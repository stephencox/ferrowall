// BaseTableWidget.js's tables: `left` (a header and its value per row, a value of several
// lines listed under its header), `top` (column headers, then rows) and `none` (rows only).
import Box from "@mui/material/Box";
import type { ReactNode } from "react";

type Cell = ReactNode;

export function TableWidget(
  props:
    | { rows: Array<[Cell, Cell | Cell[]]> }
    | { header: Cell[]; rows: Cell[][] }
    | { headerless: true; rows: Cell[][] },
) {
  if ("header" in props || "headerless" in props) {
    const header = "header" in props ? props.header : undefined;
    const columns = header?.length ?? props.rows[0]?.length ?? 1;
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
        {header && (
          <Box role="row" sx={{ display: "contents", fontWeight: 600 }}>
            {header.map((cell, index) => (
              <Box role="columnheader" key={index}>
                {cell}
              </Box>
            ))}
          </Box>
        )}
        {props.rows.map((row, at) => (
          <Box role="row" key={at} sx={{ display: "contents" }}>
            {row.map((cell, index) => (
              <Box role="cell" key={index} sx={{ overflowWrap: "anywhere" }}>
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
      {props.rows.map(([head, value], at) => (
        <Box
          role="row"
          key={at}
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
            {head}
          </Box>
          <Box role="cell" sx={{ flex: "1 1 50%", overflowWrap: "anywhere" }}>
            {Array.isArray(value)
              ? value.map((line, index) => <div key={index}>{line}</div>)
              : value}
          </Box>
        </Box>
      ))}
    </Box>
  );
}
