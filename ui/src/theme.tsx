import CssBaseline from "@mui/material/CssBaseline";
import { createTheme, ThemeProvider } from "@mui/material/styles";
import type { ReactNode } from "react";

/** Light and dark, following the browser. */
export const theme = createTheme({
  colorSchemes: { light: true, dark: true },
});

/** The theme and MUI's baseline around the whole UI. The baseline declares the colour
 * scheme, so the browser draws its own parts (scrollbars, date pickers) in it too. */
export function Themed({ children }: { children: ReactNode }) {
  return (
    <ThemeProvider theme={theme}>
      <CssBaseline enableColorScheme />
      {children}
    </ThemeProvider>
  );
}
