// The arithmetic of the timing script: medians, nearest-rank 95th percentiles and the samples
// past the spec's targets, and the probe it runs in the page. The browser side is
// bin/timing.mjs.

/** The spec's targets, in milliseconds. */
export const LAYOUT_TARGET = 200;
export const REVISIT_TARGET = 100;

/** @param {number[]} sorted ascending */
function median(sorted) {
  const mid = sorted.length >> 1;
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

/** Nearest rank: the value at position ceil(0.95 n) of the ascending values. */
function p95(sorted) {
  return sorted[Math.ceil(0.95 * sorted.length) - 1];
}

/** @param {(number | null)[]} values */
function stats(values) {
  const sorted = values.filter((value) => value !== null).sort((a, b) => a - b);
  if (sorted.length === 0) return { median: null, p95: null, count: 0 };
  return { median: median(sorted), p95: p95(sorted), count: sorted.length };
}

/**
 * @param {{url: string, layout: number | null, data: number | null,
 *   revisit: number | null}[]} samples milliseconds; null is not measured
 */
export function summarize(samples) {
  const column = (key) => {
    const { median, p95 } = stats(samples.map((sample) => sample[key]));
    return { median, p95 };
  };
  const over = [];
  for (const { url, layout, revisit } of samples) {
    if (layout !== null && layout > LAYOUT_TARGET)
      over.push({ url, what: "layout", ms: layout });
    if (revisit !== null && revisit > REVISIT_TARGET)
      over.push({ url, what: "revisit", ms: revisit });
  }
  return {
    pages: samples.length,
    layout: column("layout"),
    data: column("data"),
    revisit: {
      ...column("revisit"),
      count: stats(samples.map((sample) => sample.revisit)).count,
    },
    over,
  };
}

/**
 * The value of `main[data-path]` for a page's URL: the Shell sets it to the pathname and the
 * search, without the hash.
 * @param {string} url
 */
export function markerPath(url) {
  const { pathname, search } = new URL(url, "http://host");
  return pathname + search;
}

/** The selector for the `main` showing `path`; the value is a quoted, escaped string. */
export function markerSelector(path) {
  return `main[data-path=${JSON.stringify(path)}]`;
}

/** A page's grid, and its data rows: not the one "No results found" row (a single colspan
 * cell), or its cards. */
export const GRID = "[data-grid]";
export const ROWS = "tbody tr:not(:has(> td[colspan])), [data-card]";

/** The first grid inside the `main` showing `path`. */
export function gridSelector(path) {
  return `${markerSelector(path)} ${GRID}`;
}

/**
 * Runs in the page, through `page.evaluate`, so it uses nothing from this module. Moves the
 * SPA to `target` as a menu link does, and stamps `performance.now()` at the pushState
 * (`start`), when `marker` first matches (`layout`) and when the first `grid` inside it first
 * holds one of `rows` (`rows`). The page's own clock, so the time Playwright takes to poll and
 * to queue behind the page's rendering is not counted. The stamps are on
 * `window.ferrowallTiming`; a new call stops the last one's observer.
 * @param {{target: string, marker: string, grid: string, rows: string}} probe
 */
export function navigateAndStamp({ target, marker, grid, rows }) {
  window.ferrowallTiming?.observer.disconnect();
  const stamps = { start: 0, layout: null, rows: null };
  const check = () => {
    const main = document.querySelector(marker);
    if (!main) return;
    const now = performance.now();
    stamps.layout ??= now;
    if (stamps.rows === null && main.querySelector(grid)?.querySelector(rows)) {
      stamps.rows = now;
      observer.disconnect();
    }
  };
  // Checked after each change, and once at the next frame: a hash tab of the page already
  // shown keeps its marker and may change nothing, and the frame waits for any render the
  // navigation set off, so that render is counted.
  const observer = new MutationObserver(check);
  observer.observe(document, {
    subtree: true,
    childList: true,
    attributeFilter: ["data-path"],
  });
  window.ferrowallTiming = { stamps, observer };
  stamps.start = performance.now();
  history.pushState(null, "", target);
  dispatchEvent(new Event("ferrowall:navigate"));
  requestAnimationFrame(check);
}

/**
 * The probe's stamps as milliseconds from the pushState; null for one not stamped.
 * @param {{start: number, layout: number | null, rows: number | null}} stamps
 */
export function sinceStart({ start, layout, rows }) {
  const since = (stamp) => (stamp === null ? null : stamp - start);
  return { layout: since(layout), rows: since(rows) };
}

/**
 * The requests in flight. A request is tracked by the object itself, so one that began before
 * tracking did (its end is then unmatched) can't push the count below what is really pending.
 * @param {() => number} [now]
 */
export function flightTracker(now = () => performance.now()) {
  const pending = new Set();
  return {
    lastDone: 0,
    start(request) {
      pending.add(request);
    },
    end(request) {
      pending.delete(request);
      this.lastDone = now();
    },
    get busy() {
      return pending.size > 0;
    },
  };
}

/**
 * The page to load whole before measuring: the app has no page of its own at /ui/, so the
 * first measured page is entered from the last, as the SPA is entered from another page.
 * @param {string[]} urls the pages to measure, in order
 */
export function warmupUrl(urls) {
  return urls.length > 1 ? urls[urls.length - 1] : urls[0];
}

/**
 * Whether a request counts toward "the data is in": calls to the API and to ferrowall's own
 * endpoints, but not the streams (`.../stream`, `.../stream/1`, `.../stream_log`) a page such as
 * the dashboard holds open for as long as it is shown.
 * @param {string} url
 */
export function countsAsData(url) {
  const { pathname } = new URL(url, "http://host");
  if (!/^\/(api|ferrowall)\//.test(pathname)) return false;
  return !/\/stream(_[a-z]+)?(\/|$)/.test(pathname);
}

/**
 * Splits a run's outcomes into the samples and the count of pages ferrowall doesn't draw (its
 * "This page opens in the PHP GUI." placeholder), which get no sample at all.
 * @param {({sample: object} | {skipped: true})[]} outcomes
 */
export function tally(outcomes) {
  const samples = [];
  let skipped = 0;
  for (const outcome of outcomes) {
    if ("skipped" in outcome) skipped += 1;
    else samples.push(outcome.sample);
  }
  return { samples, skipped };
}
