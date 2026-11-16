// Lobby, Reporting and Power pages ported from the PHP GUI.
//
// pages: OPNsense menu URL -> { feature, parts }. Entries here override
//   ui/src/pages.js. A part may be a string (see pages.js) or an object
//   { type, ... }: "form" with { form }, "grid" with { spec }, "read" with
//   { read }, or the name of a component in `parts` below.
// parts: component name -> React component, rendered as <Component {...part} feature={feature} />.
//
// Each page family lives in ui/src/areas/lobby/<family>.jsx and exports its
// own { pages, parts }; this file merges them.
import "./lobby/lobby.css";
import * as dashboard from "./lobby/dashboard.jsx";
import * as unbound from "./lobby/unbound.jsx";
import * as netflow from "./lobby/netflow.jsx";
import * as index from "./lobby/index.jsx";

const families = [dashboard, unbound, netflow, index];

export const pages = Object.assign({}, ...families.map((family) => family.pages));

export const parts = Object.assign({}, ...families.map((family) => family.parts));
