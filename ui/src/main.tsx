import CssBaseline from "@mui/material/CssBaseline";
import { ThemeProvider } from "@mui/material/styles";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { TranslationsProvider } from "./i18n";
import { Shell } from "./shell/Shell";
import { theme } from "./theme";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <ThemeProvider theme={theme}>
        <CssBaseline />
        <TranslationsProvider>
          <Shell />
        </TranslationsProvider>
      </ThemeProvider>
    </StrictMode>,
  );
}
