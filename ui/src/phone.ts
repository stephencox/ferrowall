// Whether the screen is a phone's: narrower than MUI's `sm` (600 px). Below it lists become
// cards and page-owned dialogs fill the screen. `defaultMatches` keeps the desktop layout
// where there is no media query to ask, and `noSsr` answers on the first render, so nothing
// is drawn the desktop way first.
import { useTheme } from "@mui/material/styles";
import useMediaQuery from "@mui/material/useMediaQuery";

export function usePhone(): boolean {
  const theme = useTheme();
  return !useMediaQuery(theme.breakpoints.up("sm"), {
    defaultMatches: true,
    noSsr: true,
  });
}
