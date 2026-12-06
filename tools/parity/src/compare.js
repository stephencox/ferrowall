// Decides whether a ferrowall page shows what the stock page shows. The stock page is the
// reference: everything it shows must appear in ferrowall's page, but ferrowall may show more
// (a page title, a help toggle). Both signatures come from src/signature.js.
import {
  GENERATED_KEY,
  PLACEHOLDER_OPTIONS,
  SHELL_API,
  TEXT_FURNITURE,
} from "./masks.js";

/** Text as a reader compares it: spaces collapsed, trailing ":" and "*" dropped, lower case. */
export const normalise = (text) =>
  text
    .replace(/ /g, " ")
    .replace(/\s+/g, " ")
    .replace(/[\s:*]+$/, "")
    .trim()
    .toLowerCase();

/** An API path with record UUIDs, trailing slashes, underscores and case ironed out. */
// A Unix time in a path (Insight asks up to "now") is each side's own second: TIME.
const canonicalApi = (path) =>
  path
    .replace(/\/[0-9a-f-]{36}$/, "/UUID")
    .replace(/\/1[0-9]{9}(?=[/?]|$)/g, "/TIME")
    .replace(/\/+$/, "")
    .replace(/_/g, "")
    .toLowerCase();

const TEXT_FIELDS = ["heads", "tabs", "th", "labels", "buttons"];

function missingText(php, shown) {
  const missing = [];
  for (const field of TEXT_FIELDS) {
    for (const piece of php[field]) {
      const text = normalise(piece);
      if (text.length > 1 && !shown.includes(text) && !missing.includes(text))
        missing.push(text);
    }
  }
  return missing.map((text) => `text not shown: ${JSON.stringify(text)}`);
}

const hasFields = (sig) =>
  TEXT_FIELDS.some((field) =>
    sig[field].some((piece) => normalise(piece).length > 1),
  ) ||
  sig.selects.some((select) => select.options.length > 0) ||
  sig.values.length > 0 ||
  sig.checked.length > 0;

/**
 * A stock page with no headings, labels, fields or ticks (a license, a status summary) is
 * compared by its text, so a page that is blank in ferrowall cannot match it. Spacing and
 * numbers are ignored: inline elements split text differently, and years and counts change.
 */
function bareTextDifferences(php, rust) {
  if (hasFields(php)) return [];
  const loose = (text) => text.replace(/ /g, "");
  const shown = loose(normalise(rust.text).replace(/[0-9]+/g, "#"));
  const missing = [];
  for (const piece of php.text.split(" | ")) {
    const text = normalise(piece).replace(/[0-9]+/g, "#");
    if (
      text.replace(/[^a-z]/g, "").length < 3 ||
      TEXT_FURNITURE.some((furniture) => furniture.test(text))
    )
      continue;
    if (!shown.includes(loose(text)) && !missing.includes(text))
      missing.push(text);
  }
  return missing.map((text) => `text not shown: ${JSON.stringify(text)}`);
}

function selectDifferences(php, rust, shown) {
  const reasons = [];
  const rustOptions = rust.selects.map(
    (select) => new Set(select.options.map(normalise)),
  );
  const anyRustOption = new Set(rustOptions.flatMap((options) => [...options]));
  const rustSelected = rust.selects.flatMap((select) =>
    (select.selected ?? []).map(normalise),
  );
  for (const select of php.selects) {
    const wanted = new Set(
      select.options
        .map(normalise)
        .filter((option) => !PLACEHOLDER_OPTIONS.has(option)),
    );
    if (wanted.size === 0) continue;
    let lost;
    if (select.multiple) {
      // A multiple select's options may be offered by any dropdown, or shown as picked chips.
      lost = [...wanted].filter(
        (option) => !anyRustOption.has(option) && !shown.includes(option),
      );
      const picked = (select.selected ?? [])
        .map(normalise)
        .filter((option) => !PLACEHOLDER_OPTIONS.has(option));
      const unpicked = picked.filter(
        (option) => !rustSelected.includes(option) && !shown.includes(option),
      );
      if (unpicked.length)
        reasons.push(
          `starts with ${JSON.stringify(unpicked.slice(0, 3))} picked in PHP`,
        );
    } else {
      // A single select is matched with the ferrowall dropdown that offers most of its options.
      const best = rustOptions.reduce(
        (top, options) =>
          overlap(wanted, options) > overlap(wanted, top) ? options : top,
        new Set(),
      );
      lost = [...wanted].filter((option) => !best.has(option));
      const chosen = (select.selected ?? []).map(normalise)[0];
      if (
        chosen &&
        !PLACEHOLDER_OPTIONS.has(chosen) &&
        !rustSelected.includes(chosen)
      ) {
        reasons.push(`starts on ${JSON.stringify(chosen)} in PHP`);
      }
    }
    if (lost.length)
      reasons.push(
        `options missing ${lost.length}/${wanted.size}, e.g. ${JSON.stringify(lost.slice(0, 4))}`,
      );
  }
  return reasons;
}

const overlap = (a, b) => [...a].filter((item) => b.has(item)).length;

function valueDifferences(php, rust, shown, liveValues) {
  const masked = (value) =>
    liveValues.reduce(
      (text, live) => text.replace(live, "<live>"),
      normalise(value).replace(GENERATED_KEY, "<key>"),
    );
  const rustValues = rust.values.map(masked);
  const reasons = [];
  for (const value of php.values) {
    const text = masked(value);
    const index = rustValues.indexOf(text);
    if (index >= 0) rustValues.splice(index, 1);
    else if (!shown.includes(text))
      reasons.push(
        `field value ${JSON.stringify(text.slice(0, 40))} not shown`,
      );
  }
  return reasons;
}

function tickDifferences(php, rust) {
  if (php.checked.length !== rust.checked.length) {
    return [
      `${php.checked.length} ticked in PHP, ${rust.checked.length} in ferrowall`,
    ];
  }
  const names = (tick) =>
    new Set(
      [normalise(tick.row ?? ""), normalise(tick.own ?? "")].filter(Boolean),
    );
  const unpaired = [...rust.checked];
  const lost = [];
  for (const tick of php.checked) {
    const wanted = names(tick);
    // Pair by the row or own label; a tick without a label pairs with any unlabelled one.
    const index = unpaired.findIndex(
      (other) => overlap(wanted, names(other)) > 0,
    );
    const fallback = unpaired.findIndex(
      (other) => names(other).size === 0 || wanted.size === 0,
    );
    const hit = index >= 0 ? index : fallback;
    if (hit < 0) lost.push([...wanted]);
    else unpaired.splice(hit, 1);
  }
  return lost.length
    ? [`ticked in PHP, not in ferrowall: ${JSON.stringify(lost.slice(0, 3))}`]
    : [];
}

function apiDifferences(php, rust, url, previousRustApi) {
  const phpShell = new Set(SHELL_API.php.map(canonicalApi));
  const rustShell = new Set(SHELL_API.rust.map(canonicalApi));
  const phpApi = new Set(
    php.api.map(canonicalApi).filter((path) => !phpShell.has(path)),
  );
  let rustApi = new Set(
    rust.api
      .filter((path) => !path.includes("stream"))
      .map(canonicalApi)
      .filter((path) => !rustShell.has(path)),
  );
  // A log page's poll can land after the next page has started loading.
  const lingering = new Set(
    previousRustApi
      .map(canonicalApi)
      .filter((path) => path.includes("/log") && !phpApi.has(path)),
  );
  rustApi = new Set([...rustApi].filter((path) => !lingering.has(path)));
  // A legacy .php page renders its data on the server; ferrowall reads the same data over
  // the API, so only the calls the stock page makes too are compared.
  const path = url.split("#")[0].split("?")[0];
  const landed = php.url.split("#")[0].split("?")[0];
  let serverRendered = false;
  if (path.includes(".php") || path === "/" || landed.endsWith(".php")) {
    serverRendered = [...rustApi].some((call) => !phpApi.has(call));
    rustApi = new Set([...rustApi].filter((call) => phpApi.has(call)));
  }
  const reasons = [];
  const phpOnly = [...phpApi].filter((call) => !rustApi.has(call)).sort();
  const rustOnly = [...rustApi].filter((call) => !phpApi.has(call)).sort();
  if (phpOnly.length)
    reasons.push(`api calls only in PHP: ${phpOnly.join(", ")}`);
  if (rustOnly.length)
    reasons.push(`api calls only in ferrowall: ${rustOnly.join(", ")}`);
  return { reasons, serverRendered };
}

/**
 * Compares one page's stock signature with ferrowall's.
 * `context.url` is the page's menu URL; `context.previousRustApi` the ferrowall API calls of
 * the page captured just before, whose late log polls are not held against this one;
 * `context.liveValues` patterns for field values the page fills live (masks.js LIVE_FIELD_VALUES).
 */
export function compare(php, rust, context) {
  if (!php || !rust)
    return { ok: false, reasons: ["NOT CAPTURED"], serverRendered: false };
  // A bootstrap-select button shows the selected option; ferrowall's native select does too.
  // With several picked, the button joins them ("A , B"): the same picks shown by a ferrowall
  // multiple select count as that text.
  const joined = (select) =>
    select.multiple && (select.selected ?? []).length > 1
      ? [", ", " , "].map((separator) =>
          normalise(select.selected.join(separator)),
        )
      : [];
  const shown = [
    normalise(rust.text),
    ...rust.selects.flatMap((select) => (select.selected ?? []).map(normalise)),
    ...rust.selects.flatMap(joined),
  ].join(" | ");
  const api = apiDifferences(php, rust, context.url, context.previousRustApi);
  const reasons = [
    ...missingText(php, shown),
    ...bareTextDifferences(php, rust),
    ...selectDifferences(php, rust, shown),
    ...valueDifferences(php, rust, shown, context.liveValues ?? []),
    ...tickDifferences(php, rust),
    ...(php.rowsOn !== rust.rowsOn || php.rowsOff !== rust.rowsOff
      ? [
          `grid rows on/off PHP ${php.rowsOn}/${php.rowsOff}, ferrowall ${rust.rowsOn}/${rust.rowsOff}`,
        ]
      : []),
    ...api.reasons,
  ];
  return {
    ok: reasons.length === 0,
    reasons,
    serverRendered: api.serverRendered,
  };
}
