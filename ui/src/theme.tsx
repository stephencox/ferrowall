import CssBaseline from "@mui/material/CssBaseline";
import { alpha, createTheme, ThemeProvider } from "@mui/material/styles";
import type { ReactNode } from "react";

/** Monospace stack for addresses, ports, MAC addresses and keys. */
export const MONO =
  'ui-monospace, "SFMono-Regular", Menlo, Consolas, "Liberation Mono", monospace';

const SIDEBAR_BASE = {
  background: "#1B2330",
  text: "#C5CCD6",
  active: "#FFFFFF",
  activeBar: "#F28C28",
};

/** The navigation sidebar is dark in both modes, so its items' hover, keyboard focus and
 * selected states come from its own colours, not the light scheme's `action` ones. */
export const SIDEBAR = {
  ...SIDEBAR_BASE,
  hover: alpha(SIDEBAR_BASE.text, 0.1),
  /** The keyboard focus ring. */
  focus: SIDEBAR_BASE.activeBar,
  selectedBg: alpha(SIDEBAR_BASE.activeBar, 0.12),
};

/** Height of the top bar in px. */
export const APPBAR_HEIGHT = 56;

/** Touch-target size, applied below `sm`. */
const touchTarget = { minHeight: 44, minWidth: 44 };

/** Light and dark, following the browser. */
export const theme = createTheme({
  colorSchemes: {
    light: {
      palette: {
        primary: { main: "#C2560A", contrastText: "#FFFFFF" },
        success: { main: "#2E7D32" },
        error: { main: "#C62828" },
        warning: { main: "#B45309" },
        text: { primary: "#1B2330", secondary: "#4B5563", disabled: "#7A828E" },
        divider: "#DDE1E7",
        background: { default: "#F6F7F9", paper: "#FFFFFF" },
      },
    },
    dark: {
      palette: {
        primary: { main: "#F28C28", contrastText: "#121212" },
        success: { main: "#66BB6A" },
        error: { main: "#EF5350" },
        warning: { main: "#FFA726" },
        text: { primary: "#E6E9EE", secondary: "#A9B1BD", disabled: "#8590A0" },
        divider: "#2B3340",
        background: { default: "#11151C", paper: "#171C24" },
      },
    },
  },
  shape: { borderRadius: 6 },
  typography: {
    fontFamily:
      'system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif',
  },
  components: {
    MuiButton: {
      defaultProps: { disableElevation: true },
      styleOverrides: {
        root: ({ theme: t }) => ({
          textTransform: "none",
          [t.breakpoints.down("sm")]: touchTarget,
        }),
      },
    },
    MuiIconButton: {
      styleOverrides: {
        root: ({ theme: t }) => ({
          [t.breakpoints.down("sm")]: touchTarget,
        }),
      },
    },
    MuiFab: {
      styleOverrides: {
        root: ({ theme: t }) => ({
          [t.breakpoints.down("sm")]: touchTarget,
        }),
      },
    },
    MuiTableCell: {
      styleOverrides: {
        root: { height: 36, paddingTop: 4, paddingBottom: 4 },
        head: ({ theme: t }) => ({
          fontSize: 12,
          fontWeight: 600,
          textTransform: "uppercase",
          color: t.palette.text.secondary,
          backgroundColor: alpha(t.palette.text.primary, 0.04),
        }),
      },
    },
    MuiTabs: {
      styleOverrides: {
        indicator: ({ theme: t }) => ({
          backgroundColor: t.palette.primary.main,
        }),
      },
    },
    MuiPaper: {
      defaultProps: { variant: "outlined" },
      styleOverrides: {
        outlined: ({ theme: t }) => ({
          border: `1px solid ${t.palette.divider}`,
        }),
      },
    },
    MuiAppBar: {
      defaultProps: { color: "inherit", elevation: 0 },
      styleOverrides: {
        root: ({ theme: t }) => ({
          backgroundColor: t.palette.background.paper,
          backgroundImage: "none",
          boxShadow: "none",
          // A Paper draws the outlined variant's border all round; the bar keeps only its
          // bottom one.
          border: 0,
          borderBottom: `1px solid ${t.palette.divider}`,
        }),
      },
    },
    MuiChip: { styleOverrides: { root: { borderRadius: 4 } } },
    MuiDialog: { styleOverrides: { paper: { borderRadius: 8 } } },
  },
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
