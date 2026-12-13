// A legacy form row (title cell, control cell) as stock draws it on a phone: below MUI's `md`
// breakpoint (900 px) the title sits above its control instead of beside it. Stock's
// bootstrap form does the same under its `md` width. From `md` up the styles are the
// table's own, so the desktop layout is unchanged.
import type { SxProps, Theme } from "@mui/material/styles";

/** MUI's `theme.breakpoints.down("md")`, for a rule that has no desktop value to restore. */
const BELOW_MD = "@media (max-width:899.95px)";

/** The row: a block below `md`, a table row from `md`. */
export const STACKED_ROW = {
  display: { xs: "block", md: "table-row" },
} satisfies SxProps<Theme>;

/** The cell: a block below `md`, a table cell from `md`; as wide as the row below `md`. */
export const STACKED_CELL = {
  display: { xs: "block", md: "table-cell" },
  width: { xs: "auto" },
} satisfies SxProps<Theme>;

/**
 * The title cell: stacked like `STACKED_CELL`, with no bottom border below `md` so the
 * title and its control read as one block, and `width` (the page's desktop width) from `md`.
 */
export function stackedLabel(width?: string) {
  return {
    display: { xs: "block", md: "table-cell" },
    width: { xs: "auto", ...(width === undefined ? {} : { md: width }) },
    [BELOW_MD]: { borderBottom: "none" },
  } satisfies SxProps<Theme>;
}
