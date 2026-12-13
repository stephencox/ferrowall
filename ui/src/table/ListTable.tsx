// A page's own list, as the table it draws on a desktop and as cards on a phone. Stock has
// no phone layout; its tables scroll sideways. The desktop markup is the page's table as it
// drew it, since that is what the parity tool compares with stock.
import Box from "@mui/material/Box";
import Checkbox from "@mui/material/Checkbox";
import FormControlLabel from "@mui/material/FormControlLabel";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import { useTheme } from "@mui/material/styles";
import Table, { type TableProps } from "@mui/material/Table";
import TableBody, { type TableBodyProps } from "@mui/material/TableBody";
import TableCell, { type TableCellProps } from "@mui/material/TableCell";
import TableFooter from "@mui/material/TableFooter";
import TableHead from "@mui/material/TableHead";
import TableRow, { type TableRowProps } from "@mui/material/TableRow";
import useMediaQuery from "@mui/material/useMediaQuery";
import { Fragment, type JSX, type ReactNode } from "react";
import { type CardCommand, type CardItem, GridCards } from "../grid/GridCards";

export interface ListColumn<T> {
  id: string;
  header: ReactNode;
  cell: (row: T, index: number) => ReactNode;
  /** The desktop cells' props as the page drew them (align, sx, width). */
  cellProps?: TableCellProps;
  headerProps?: TableCellProps;
  /** Its place on a phone's card. Default: the first column is the title, the rest go on
   * line two. "hide" is for a column whose actions `commands` gives. "labelled" is line
   * two as "header: value" (a bare number); an empty value keeps its header, so the
   * values after it stay in place. */
  card?: "title" | "status" | "hide" | "labelled";
}

/** One table cell as the page draws it: its content and its props (colSpan, align, sx). */
export interface ListCell {
  node: ReactNode;
  props?: TableCellProps;
}

export interface ListTableProps<T> {
  columns: ListColumn<T>[];
  rows: T[];
  rowKey: (row: T, index: number) => string;
  /** The desktop row's props as the page drew them (a status tint). */
  rowProps?: (row: T, index: number) => TableRowProps;
  /** The card's Actions menu. On a desktop, the page's own column draws them. */
  commands?: (row: T) => CardCommand[];
  /** A tap on the card. */
  open?: (row: T) => void;
  /** A phone card's status, drawn by the page: it takes the place of a `card: "status"`
   * column's, for a status whose desktop cell is also a control (a toggle). Desktop: unused. */
  status?: (row: T) => ReactNode;
  /** A child row: indented on a phone (the desktop draws whatever its cells draw). */
  isChild?: (row: T) => boolean;
  /** What an open row shows under it. Desktop: a full-width row, unless `detailCells`
   * gives its cells; phone: inside the card. */
  detail?: (row: T) => ReactNode | undefined;
  /** The desktop detail row's own cells, when the page draws more than one. */
  detailCells?: (row: T) => ListCell[] | undefined;
  /** Selection on a phone; on a desktop the page's own checkbox column does it. */
  select?: {
    checked: (row: T) => boolean;
    onChange: (row: T) => void;
    all?: {
      checked: boolean;
      indeterminate?: boolean;
      onChange: () => void;
      label: string;
    };
  };
  /** Rows above the column headers in the table head (firmware's search heading). Desktop
   * only: table rows have no place on a phone; `phoneHead` is the phone's. */
  head?: ReactNode;
  /** What a phone shows above the cards: the controls `head` holds on a desktop. */
  phoneHead?: ReactNode;
  /** Body rows after the data rows, drawn with or without rows. Phone: after the cards. */
  tail?: ListCell[][];
  /** Footer rows. Desktop: one TableFooter row each; phone: one line each in an outlined
   * box under the cards. */
  footer?: ListCell[][];
  /** A table drawn without a header row (TreeView's name and value table). Desktop only. */
  bare?: boolean;
  /** Shown instead of rows when there are none (the page's own empty text). */
  empty?: ReactNode;
  size?: "small" | "medium";
  /** What the page's own `<TableBody>` carried (a monospace body), kept on the desktop. */
  bodyProps?: TableBodyProps;
  /** What the page's own `<Table>` carried (aria-label, sx), kept on the desktop. */
  tableProps?: TableProps;
}

/** Whether a node draws anything: `undefined`, `null`, booleans and `""` don't. */
const drawn = (node: ReactNode) =>
  node !== undefined &&
  node !== null &&
  typeof node !== "boolean" &&
  node !== "";

/** A desktop row of the page's cells. Its rows and cells keep their place, which is
 * their identity. */
function CellRow({ cells }: { cells: ListCell[] }) {
  return (
    <TableRow>
      {cells.map(({ node, props }, at) => (
        <TableCell key={`cell-${String(at)}`} {...props}>
          {node}
        </TableCell>
      ))}
    </TableRow>
  );
}

/** Each row's cells that draw something, with the rows left with none dropped. */
const drawnRows = (rows: ListCell[][] | undefined) =>
  (rows ?? [])
    .map((cells) => cells.map(({ node }) => node).filter(drawn))
    .filter((nodes) => nodes.length > 0);

export function ListTable<T>(props: ListTableProps<T>): JSX.Element {
  // Below `sm` the rows are cards, as ModelGrid's are; the desktop layout is the one
  // compared with stock's.
  const phone = !useMediaQuery(useTheme().breakpoints.up("sm"), {
    defaultMatches: true,
    noSsr: true,
  });
  // `data-grid` lets the parity tool's phone check count this list's tables and cards.
  return phone ? (
    <Stack spacing={1} useFlexGap data-grid="">
      <PhoneList {...props} />
    </Stack>
  ) : (
    <Box data-grid="">
      <DesktopTable {...props} />
    </Box>
  );
}

function DesktopTable<T>({
  columns,
  rows,
  rowKey,
  rowProps,
  detail,
  detailCells,
  head,
  bare,
  tail,
  footer,
  empty,
  size,
  tableProps,
  bodyProps,
}: ListTableProps<T>) {
  return (
    <Table {...tableProps} size={size ?? tableProps?.size}>
      {(!bare || head) && (
        <TableHead>
          {head}
          {!bare && (
            <TableRow>
              {columns.map((column) => (
                <TableCell key={column.id} {...column.headerProps}>
                  {column.header}
                </TableCell>
              ))}
            </TableRow>
          )}
        </TableHead>
      )}
      <TableBody {...bodyProps}>
        {rows.length === 0 && drawn(empty) && (
          <TableRow>
            <TableCell
              colSpan={columns.length > 1 ? columns.length : undefined}
            >
              {empty}
            </TableCell>
          </TableRow>
        )}
        {rows.map((row, index) => (
          <Fragment key={rowKey(row, index)}>
            <TableRow {...rowProps?.(row, index)}>
              {columns.map((column) => (
                <TableCell key={column.id} {...column.cellProps}>
                  {column.cell(row, index)}
                </TableCell>
              ))}
            </TableRow>
            <DetailRow
              cells={detailCells?.(row)}
              extra={detail?.(row)}
              span={columns.length}
            />
          </Fragment>
        ))}
        {tail?.map((cells, at) => (
          <CellRow key={`tail-${String(at)}`} cells={cells} />
        ))}
      </TableBody>
      {footer && (
        <TableFooter>
          {footer.map((cells, at) => (
            <CellRow key={`footer-${String(at)}`} cells={cells} />
          ))}
        </TableFooter>
      )}
    </Table>
  );
}

/** An open row's detail: the page's own cells, or one cell across the table. */
function DetailRow({
  cells,
  extra,
  span,
}: {
  cells: ListCell[] | undefined;
  extra: ReactNode;
  span: number;
}) {
  if (cells) return <CellRow cells={cells} />;
  if (!drawn(extra)) return null;
  return (
    <TableRow>
      <TableCell colSpan={span}>{extra}</TableCell>
    </TableRow>
  );
}

/** Where each column goes on a card: the marked title, or the first column not placed. */
function cardLayout<T>(columns: ListColumn<T>[]) {
  const shown = columns.filter((column) => column.card !== "hide");
  const title =
    shown.find((column) => column.card === "title") ??
    shown.find((column) => column.card === undefined);
  const status = shown.find((column) => column.card === "status");
  const rest = shown.filter((column) => column !== title && column !== status);
  return { title, status, rest };
}

function PhoneList<T>({
  columns,
  rows,
  rowKey,
  commands,
  open,
  isChild,
  detail,
  select,
  status: cardStatus,
  phoneHead,
  tail,
  footer,
  empty,
}: ListTableProps<T>) {
  const { title, status, rest } = cardLayout(columns);
  const items = rows.map(
    (row, index): CardItem => ({
      kind: "card",
      key: rowKey(row, index),
      child: isChild?.(row) ?? false,
      title: title?.cell(row, index),
      status: cardStatus?.(row) ?? status?.cell(row, index),
      rest: rest.map((column) => ({
        key: column.id,
        node:
          column.card === "labelled" ? (
            <>
              {column.header}: {column.cell(row, index)}
            </>
          ) : (
            column.cell(row, index)
          ),
      })),
      extra: detail?.(row),
      commands: commands?.(row) ?? [],
      open: open && (() => open(row)),
      select: select && {
        checked: select.checked(row),
        onChange: () => select.onChange(row),
      },
    }),
  );
  const all = select?.all;
  const footerRows = drawnRows(footer);
  return (
    <>
      {phoneHead}
      {all && (
        <FormControlLabel
          label={all.label}
          sx={{ ml: 0 }}
          control={
            <Checkbox
              size="small"
              checked={all.checked}
              indeterminate={all.indeterminate}
              onChange={all.onChange}
            />
          }
        />
      )}
      {rows.length === 0 && drawn(empty) && <Box sx={{ px: 1 }}>{empty}</Box>}
      {items.length > 0 && <GridCards items={items} />}
      {drawnRows(tail).map((nodes, at) => (
        <Box key={`tail-${String(at)}`} sx={{ px: 1 }}>
          <Line nodes={nodes} />
        </Box>
      ))}
      {footerRows.length > 0 && (
        <Paper variant="outlined" sx={{ p: 1, minWidth: 0 }}>
          <Stack spacing={1} useFlexGap>
            {footerRows.map((nodes, at) => (
              <Line key={`footer-${String(at)}`} nodes={nodes} />
            ))}
          </Stack>
        </Paper>
      )}
    </>
  );
}

/** One row's cells on one line, wrapping rather than widening the screen. */
function Line({ nodes }: { nodes: ReactNode[] }) {
  return (
    <Stack
      direction="row"
      spacing={1}
      useFlexGap
      sx={{ flexWrap: "wrap", alignItems: "center", minWidth: 0 }}
    >
      {nodes.map((node, at) => (
        <Box
          key={`cell-${String(at)}`}
          sx={{ minWidth: 0, overflowWrap: "anywhere" }}
        >
          {node}
        </Box>
      ))}
    </Stack>
  );
}
