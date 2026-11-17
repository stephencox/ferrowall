import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { TranslationsProvider } from "./i18n";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <TranslationsProvider>
        <main />
      </TranslationsProvider>
    </StrictMode>,
  );
}
