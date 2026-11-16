// Merges the per-area page registries (one file per top-level menu section).
import * as lobby from "./lobby.jsx";
import * as system from "./system.jsx";
import * as interfaces from "./interfaces.jsx";
import * as firewall from "./firewall.jsx";
import * as vpn from "./vpn.jsx";
import * as services from "./services.jsx";

const all = [lobby, system, interfaces, firewall, vpn, services];

export const areaPages = Object.assign({}, ...all.map((area) => area.pages));
export const areaParts = Object.assign({}, ...all.map((area) => area.parts));
