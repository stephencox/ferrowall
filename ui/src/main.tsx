import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { startBoot } from "./boot";
import { TranslationsProvider } from "./i18n";
import { Shell } from "./shell/Shell";
import { Themed } from "./theme";

const root = document.getElementById("root");
if (root) {
  // Once per page load, before React: StrictMode's second effects reuse these requests.
  const boot = startBoot(window.location.pathname);
  createRoot(root).render(
    <StrictMode>
      <Themed>
        <TranslationsProvider boot={boot.translations}>
          <Shell boot={boot} />
        </TranslationsProvider>
      </Themed>
    </StrictMode>,
  );
}
