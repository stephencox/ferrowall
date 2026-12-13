// A legacy form row (title cell, control cell) as stock draws it on a phone: below MUI's `md`
// breakpoint (900 px) the title sits above its control instead of beside it. Stock's
// bootstrap form does the same under its `md` width. From `md` up the styles are the
// table's own, so the desktop layout is unchanged.
import type { SxProps, Theme } from "@mui/material/styles";

/** MUI's `theme.breakpoints.down("md")`, for a rule that has no desktop value to restore. */
const BELOW_MD = "@media (max-width:899.95px)";

/**
 * The table and its groups: blocks below `md`, so the rows' blocks get the page's width to
 * fit into instead of the table sizing itself to its widest content.
 */
export const STACKED_TABLE = {
  display: { xs: "block", md: "table" },
  width: "100%",
} satisfies SxProps<Theme>;
export const STACKED_HEAD = {
  display: { xs: "block", md: "table-header-group" },
} satisfies SxProps<Theme>;
export const STACKED_BODY = {
  display: { xs: "block", md: "table-row-group" },
} satisfies SxProps<Theme>;

export const STACKED_FOOT = {
  display: { xs: "block", md: "table-footer-group" },
} satisfies SxProps<Theme>;

/**
 * The theme's `MuiTableCell` root `height` (theme.tsx). It is a minimum on a table cell but a
 * fixed height on a block, so a stacked cell takes its content's height instead.
 */
const CELL_HEIGHT = { xs: "auto", md: 36 } as const;

/** The row: a block below `md`, a table row from `md`. */
export const STACKED_ROW = {
  display: { xs: "block", md: "table-row" },
} satisfies SxProps<Theme>;

/** The cell: a block below `md`, a table cell from `md`; as wide as the row below `md`. */
export const STACKED_CELL = {
  display: { xs: "block", md: "table-cell" },
  width: { xs: "auto" },
  height: CELL_HEIGHT,
} satisfies SxProps<Theme>;

/**
 * The title cell: stacked like `STACKED_CELL`, with no bottom border below `md` so the
 * title and its control read as one block, and `width` (the page's desktop width) from `md`.
 */
export function stackedLabel(width?: string) {
  return {
    display: { xs: "block", md: "table-cell" },
    height: CELL_HEIGHT,
    width: { xs: "auto", ...(width === undefined ? {} : { md: width }) },
    [BELOW_MD]: { borderBottom: "none" },
  } satisfies SxProps<Theme>;
}

/** Help text wraps anywhere below `md` so an unbroken example (a DN, a URL) fits a phone. */
export const WRAP_HELP = {
  overflowWrap: { xs: "anywhere", md: "normal" },
} satisfies SxProps<Theme>;

/**
 * A legacy form's Save row: below `md` it sticks to the bottom of the screen, so Save stays
 * in reach however long the form is, with `ActionBar`'s look. From `md` the row is the
 * table's own.
 */
export const STICKY_SAVE = {
  [BELOW_MD]: {
    position: "sticky",
    bottom: 0,
    zIndex: 1,
    bgcolor: "background.paper",
    borderTop: 1,
    borderColor: "divider",
  },
} satisfies SxProps<Theme>;
