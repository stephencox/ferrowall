import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource/source-sans-3/400.css";
import "@fontsource/source-sans-3/600.css";
import "@fontsource/source-sans-3/700.css";
import "@fontsource/jetbrains-mono/400.css";
import { App } from "./App.jsx";
import "./styles.css";

// The page components carried over from the first UI (Status.jsx) call fetch
// directly; give them the session token the same way lib/api.js does.
const rawFetch = window.fetch.bind(window);
window.fetch = (url, options = {}) => {
  const headers = new Headers(options.headers || {});
  let token = "";
  try {
    token = sessionStorage.getItem("opnsense-token") || "";
  } catch {
    token = "";
  }
  if (token && !headers.has("authorization")) headers.set("authorization", `Bearer ${token}`);
  return rawFetch(url, { ...options, headers });
};

// A stock-GUI URL opened directly (bookmark, typed, or a server redirect such as
// /ui/firewall/filter or /system_general.php?if=lan#tab) becomes this app's hash route.
if (window.location.pathname !== "/" && !window.location.hash.startsWith("#/")) {
  const fragment = window.location.hash ? `!${window.location.hash.slice(1)}` : "";
  window.history.replaceState(null, "", `/#${window.location.pathname}${window.location.search}${fragment}`);
}

createRoot(document.getElementById("root")).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
