import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { TranslationsProvider } from "./i18n";
import { Shell } from "./shell/Shell";
import { Themed } from "./theme";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <Themed>
        <TranslationsProvider>
          <Shell />
        </TranslationsProvider>
      </Themed>
    </StrictMode>,
  );
}
