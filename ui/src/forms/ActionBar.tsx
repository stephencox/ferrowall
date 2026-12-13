// A row of buttons. On a phone it sticks to the bottom of the screen, so Save stays in reach
// however long the form is; stock has no such bar, its buttons sit below the form.
import Box from "@mui/material/Box";
import type { SxProps, Theme } from "@mui/material/styles";
import type { ReactNode } from "react";

export function ActionBar({
  children,
  sx = [],
}: {
  children: ReactNode;
  /** The page's own spacing or alignment of its buttons, as the bar replaces its row. */
  sx?: SxProps<Theme>;
}) {
  return (
    <Box
      data-actionbar=""
      sx={[
        (theme) => ({
          display: "flex",
          gap: 1,
          [theme.breakpoints.down("md")]: {
            position: "sticky",
            bottom: 0,
            zIndex: 1,
            py: 1,
            bgcolor: "background.paper",
            borderTop: 1,
            borderColor: "divider",
          },
        }),
        ...(Array.isArray(sx) ? sx : [sx]),
      ]}
    >
      {children}
    </Box>
  );
}
