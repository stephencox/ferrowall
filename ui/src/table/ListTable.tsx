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
import TableBody from "@mui/material/TableBody";
import TableCell, { type TableCellProps } from "@mui/material/TableCell";
import TableFooter from "@mui/material/TableFooter";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import useMediaQuery from "@mui/material/useMediaQuery";
import { Children, Fragment, type JSX, type ReactNode } from "react";
import { type CardCommand, type CardItem, GridCards } from "../grid/GridCards";

export interface ListColumn<T> {
  id: string;
  header: ReactNode;
  cell: (row: T, index: number) => ReactNode;
  /** The desktop cells' props as the page drew them (align, sx, width). */
  cellProps?: TableCellProps;
  headerProps?: TableCellProps;
  /** Its place on a phone's card. Default: the first column is the title, the rest go on
   * line two. "hide" is for a column whose actions `commands` gives. */
  card?: "title" | "status" | "hide";
}

export interface ListTableProps<T> {
  columns: ListColumn<T>[];
  rows: T[];
  rowKey: (row: T, index: number) => string;
  /** The card's Actions menu. On a desktop, the page's own column draws them. */
  commands?: (row: T) => CardCommand[];
  /** A tap on the card. */
  open?: (row: T) => void;
  /** A child row: indented on a phone (the desktop draws whatever its cells draw). */
  isChild?: (row: T) => boolean;
  /** What an open row shows under it. Desktop: a full-width row; phone: inside the card. */
  detail?: (row: T) => ReactNode | undefined;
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
  /** Rows above the column headers in the table head (firmware's search heading). */
  head?: ReactNode;
  /** Footer cells. Desktop: one TableFooter row; phone: an outlined box under the cards. */
  footer?: ReactNode[];
  /** Shown instead of rows when there are none (the page's own empty text). */
  empty?: ReactNode;
  size?: "small" | "medium";
  /** What the page's own `<Table>` carried (aria-label, sx), kept on the desktop. */
  tableProps?: TableProps;
}

/** Whether a node draws anything: `undefined`, `null`, booleans and `""` don't. */
const drawn = (node: ReactNode) =>
  node !== undefined &&
  node !== null &&
  typeof node !== "boolean" &&
  node !== "";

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
  detail,
  head,
  footer,
  empty,
  size,
  tableProps,
}: ListTableProps<T>) {
  return (
    <Table {...tableProps} size={size ?? tableProps?.size}>
      <TableHead>
        {head}
        <TableRow>
          {columns.map((column) => (
            <TableCell key={column.id} {...column.headerProps}>
              {column.header}
            </TableCell>
          ))}
        </TableRow>
      </TableHead>
      <TableBody>
        {rows.length === 0 && drawn(empty) && (
          <TableRow>
            <TableCell colSpan={columns.length}>{empty}</TableCell>
          </TableRow>
        )}
        {rows.map((row, index) => {
          const extra = detail?.(row);
          return (
            <Fragment key={rowKey(row, index)}>
              <TableRow>
                {columns.map((column) => (
                  <TableCell key={column.id} {...column.cellProps}>
                    {column.cell(row, index)}
                  </TableCell>
                ))}
              </TableRow>
              {drawn(extra) && (
                <TableRow>
                  <TableCell colSpan={columns.length}>{extra}</TableCell>
                </TableRow>
              )}
            </Fragment>
          );
        })}
      </TableBody>
      {footer && (
        <TableFooter>
          <TableRow>
            {/* `Children.map` keys the cells by their place, which never changes. */}
            {Children.map(footer, (node) => (
              <TableCell>{node}</TableCell>
            ))}
          </TableRow>
        </TableFooter>
      )}
    </Table>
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
      status: status?.cell(row, index),
      rest: rest.map((column) => ({
        key: column.id,
        node: column.cell(row, index),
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
  const cells = footer?.filter(drawn) ?? [];
  return (
    <>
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
      {cells.length > 0 && (
        <Paper variant="outlined" sx={{ p: 1, minWidth: 0 }}>
          <Stack
            direction="row"
            spacing={1}
            useFlexGap
            sx={{ flexWrap: "wrap", alignItems: "center" }}
          >
            {/* `Children.map` keys the cells by their place, which never changes. */}
            {Children.map(cells, (node) => (
              <Box sx={{ minWidth: 0, overflowWrap: "anywhere" }}>{node}</Box>
            ))}
          </Stack>
        </Paper>
      )}
    </>
  );
}
