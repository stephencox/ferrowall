// Firewall: Rules (/ui/firewall/filter), ported from filter_rule.volt (26.7).
import { FirewallRules } from "./rules/RulesPage.jsx";

export const pages = {
  "/ui/firewall/filter": { feature: null, parts: [{ type: "fwRules" }] },
};

export const parts = {
  fwRules: FirewallRules,
};
