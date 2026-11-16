// Firewall pages ported from the PHP GUI (OPNsense 26.7).
//
// pages: OPNsense menu URL -> { feature, parts }. Entries here override
//   ui/src/pages.js. A part may be a string (see pages.js) or an object
//   { type, ... }: "form" with { form }, "grid" with { spec }, "read" with
//   { read }, or the name of a component in `parts` below.
// parts: component name -> React component, rendered as <Component {...part} feature={feature} />.
//
// Each controller group lives in ui/src/areas/firewall/<group>.jsx and exports
// its own { pages, parts }; this file merges them.
import * as rules from "./firewall/rules.jsx";
import * as nat from "./firewall/nat.jsx";
import * as objects from "./firewall/objects.jsx";
import * as alias from "./firewall/alias.jsx";
import * as diag from "./firewall/diag.jsx";
import * as logs from "./firewall/logs.jsx";
import * as shaper from "./firewall/shaper.jsx";
import * as schedule from "./firewall/schedule.jsx";
import * as settings from "./firewall/settings.jsx";
import * as natout from "./firewall/natout.jsx";

const groups = [rules, nat, objects, alias, diag, logs, shaper, schedule, settings, natout];

export const pages = Object.assign({}, ...groups.map((group) => group.pages));

export const parts = Object.assign({}, ...groups.map((group) => group.parts));
