// A row of buttons. On a phone it sticks to the bottom of the screen, so Save stays in reach
// however long the form is; stock has no such bar, its buttons sit below the form.
import Box from "@mui/material/Box";
import type { ReactNode } from "react";

export function ActionBar({ children }: { children: ReactNode }) {
  return (
    <Box
      data-actionbar=""
      sx={(theme) => ({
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
      })}
    >
      {children}
    </Box>
  );
}
