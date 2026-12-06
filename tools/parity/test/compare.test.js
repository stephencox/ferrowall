import { test } from "node:test";
import assert from "node:assert/strict";
import { compare } from "../src/compare.js";

const page = (overrides = {}) => ({
  key: "0",
  side: "10440",
  url: "http://127.0.0.1:10440/ui/cron",
  heads: ["Cron"],
  tabs: [],
  th: ["Minutes", "Command"],
  labels: ["Enabled", "Description"],
  buttons: ["Apply"],
  text: "Cron | Minutes | Command | Enabled | Description | Apply",
  selects: [{ multiple: false, options: ["WAN", "LAN"], selected: ["WAN"] }],
  values: ["backup job"],
  checked: [{ row: "Enabled", own: "" }],
  rowsOn: 1,
  rowsOff: 0,
  api: ["/api/cron/settings/search_jobs"],
  ...overrides,
});
const context = { url: "/ui/cron", previousRustApi: [] };

test("identical signatures match", () => {
  const php = page();
  assert.equal(compare(php, structuredClone(php), context).ok, true);
});

test("a missing label is a difference", () => {
  const php = page();
  const rust = page({
    text: "Cron | Minutes | Command | Enabled | Apply",
    labels: ["Enabled"],
  });
  const result = compare(php, rust, context);
  assert.equal(result.ok, false);
  assert.ok(result.reasons.some((reason) => reason.includes("description")));
});

test("a side that did not load fails", () => {
  assert.deepEqual(compare(page(), null, context), {
    ok: false,
    reasons: ["NOT CAPTURED"],
    serverRendered: false,
  });
  assert.deepEqual(compare(null, page(), context), {
    ok: false,
    reasons: ["NOT CAPTURED"],
    serverRendered: false,
  });
});

test("generated key pairs do not count", () => {
  const php = page({
    values: ["mDcPxKxkWOTc0cVD1yUpd3Cqq/ZaJ5xyRqSsoE8j3Hc="],
  });
  const rust = page({
    values: ["Q2JqvY8zWb1dQ6xS9+0Kk0Tb5lWm1n2b3c4d5e6f7g8="],
  });
  assert.equal(compare(php, rust, context).ok, true);
});

test("a label shown as the selected option counts as shown", () => {
  const php = page({ labels: ["Enabled", "Description", "WAN"] });
  const rust = page({
    selects: [{ multiple: false, options: ["WAN", "LAN"], selected: ["WAN"] }],
  });
  assert.equal(compare(php, rust, context).ok, true);
});

test("a page's live field values are compared by their start", () => {
  const php = page({
    values: ["***GOT REQUEST TO CHECK FOR UPDATES*** at 04:43:55 fetch: ok"],
  });
  const rust = page({
    values: ["***GOT REQUEST TO CHECK FOR UPDATES*** at 04:44:31 fetch: ok"],
  });
  assert.equal(compare(php, rust, context).ok, false);
  const live = {
    ...context,
    liveValues: [/^\*\*\*got request to check for updates\*\*\*.*/s],
  };
  assert.equal(compare(php, rust, live).ok, true);
});

const textOnly = (text) =>
  page({
    heads: [],
    th: [],
    labels: [],
    buttons: [],
    selects: [],
    values: [],
    checked: [],
    rowsOn: 0,
    api: [],
    text,
  });

test("a blank page fails where the stock page shows only text", () => {
  const php = textOnly(
    "OPNsense® is Copyright © 2014-2026 Deciso B.V. | All rights reserved.",
  );
  const result = compare(php, textOnly(""), context);
  assert.equal(result.ok, false);
  assert.ok(
    result.reasons.some((reason) => reason.includes("all rights reserved")),
  );
});

test("text-only pages ignore spacing and numbers", () => {
  const php = textOnly(
    "OPNsense® is Copyright © 2014-2026 Deciso B.V. | All rights reserved.",
  );
  const rust = textOnly(
    "License | OPNsense ® is Copyright © 2014-2027 Deciso B.V. | All rights reserved.",
  );
  assert.equal(compare(php, rust, context).ok, true);
});

test("a grid's paging line is not compared as text", () => {
  const php = textOnly("No results found | Showing 0 to 0 of 0 entries");
  assert.equal(
    compare(php, textOnly("No results found! | 0 entries"), context).ok,
    true,
  );
});

test("a multiple select's picks count as the stock button's joined text", () => {
  const select = {
    multiple: true,
    options: ["LABDHCP", "LABRELAY", "LAN"],
    selected: ["LABDHCP", "LAN"],
  };
  const php = page({
    buttons: ["Apply", "LABDHCP , LAN"],
    text: "Cron | Minutes | Command | Enabled | Description | Apply | LABDHCP , LAN",
    selects: [select],
  });
  const rust = page({ selects: [select] });
  assert.equal(compare(php, rust, context).ok, true);
  const fewer = page({ selects: [{ ...select, selected: ["LAN"] }] });
  assert.ok(
    compare(php, fewer, context).reasons.some((reason) =>
      reason.includes("labdhcp , lan"),
    ),
  );
});

test("a time in an API path counts as the same call on both sides", () => {
  // Insight asks up to "now": each side's second differs; another number still counts.
  const asked = (to) =>
    page({
      api: [
        `/api/diagnostics/networkinsight/timeserie/FlowInterfaceTotals/bps/1796511600/${to}/30/if,direction`,
      ],
    });
  assert.equal(compare(asked(1796520357), asked(1796520360), context).ok, true);
  const other = page({ api: ["/api/diagnostics/networkinsight/top/a/30"] });
  const changed = page({ api: ["/api/diagnostics/networkinsight/top/a/31"] });
  assert.equal(compare(other, changed, context).ok, false);
});
