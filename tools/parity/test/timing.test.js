import assert from "node:assert/strict";
import { test } from "node:test";
import { LAYOUT_TARGET, REVISIT_TARGET, summarize } from "../src/timing.js";

const sample = (url, layout, data, revisit) => ({
  url,
  layout,
  data,
  revisit,
});

test("the targets are the spec's", () => {
  assert.equal(LAYOUT_TARGET, 200);
  assert.equal(REVISIT_TARGET, 100);
});

test("medians and nearest-rank p95 over ten samples", () => {
  const samples = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100].map((n) =>
    sample(`/ui/p${n}`, n, n * 2, null),
  );
  const result = summarize(samples);
  assert.equal(result.pages, 10);
  // Median of an even count is the mean of the middle two.
  assert.deepEqual(result.layout, { median: 55, p95: 100 });
  assert.deepEqual(result.data, { median: 110, p95: 200 });
});

test("p95 is nearest-rank: the value at ceil(0.95 n)", () => {
  const samples = Array.from({ length: 20 }, (_, i) =>
    sample(`/ui/p${i}`, i + 1, null, null),
  );
  assert.equal(summarize(samples).layout.p95, 19);
});

test("nulls are ignored", () => {
  const result = summarize([
    sample("/ui/a", 100, null, 50),
    sample("/ui/b", 300, 900, null),
    sample("/ui/c", null, 100, 70),
  ]);
  assert.equal(result.pages, 3);
  assert.deepEqual(result.layout, { median: 200, p95: 300 });
  assert.deepEqual(result.data, { median: 500, p95: 900 });
  assert.deepEqual(result.revisit, { median: 60, p95: 70, count: 2 });
});

test("no values at all gives nulls and a zero count", () => {
  const result = summarize([sample("/ui/a", null, null, null)]);
  assert.deepEqual(result.layout, { median: null, p95: null });
  assert.deepEqual(result.revisit, { median: null, p95: null, count: 0 });
  assert.deepEqual(result.over, []);
});

test("over lists exactly the samples past a target", () => {
  const result = summarize([
    sample("/ui/a", 200, null, 100),
    sample("/ui/b", 201, null, 101),
    sample("/ui/c", 500, null, 40),
    sample("/ui/d", 10, null, 250),
  ]);
  assert.deepEqual(result.over, [
    { url: "/ui/b", what: "layout", ms: 201 },
    { url: "/ui/b", what: "revisit", ms: 101 },
    { url: "/ui/c", what: "layout", ms: 500 },
    { url: "/ui/d", what: "revisit", ms: 250 },
  ]);
});

test("the marker path keeps the search and drops the hash", async () => {
  const { markerPath } = await import("../src/timing.js");
  assert.equal(
    markerPath("/interfaces.php?if=lan#x"),
    "/interfaces.php?if=lan",
  );
  assert.equal(markerPath("/ui/cron#jobs"), "/ui/cron");
  assert.equal(markerPath("/ui/cron"), "/ui/cron");
});

test("the marker selector quotes and escapes the path", async () => {
  const { markerSelector } = await import("../src/timing.js");
  assert.equal(
    markerSelector('/a?x="y"&z=\\'),
    'main[data-path="/a?x=\\"y\\"&z=\\\\"]',
  );
});

test("a request that ended unseen does not hide one still pending", async () => {
  const { flightTracker } = await import("../src/timing.js");
  const early = {};
  const later = {};
  const flight = flightTracker(() => 7);
  flight.start(later);
  // `early` began before tracking: its end arrives with no start.
  flight.end(early);
  assert.equal(flight.busy, true);
  flight.end(later);
  assert.equal(flight.busy, false);
  assert.equal(flight.lastDone, 7);
});

test("the warm-up page is the last, so the first is entered by navigation", async () => {
  const { warmupUrl } = await import("../src/timing.js");
  assert.equal(warmupUrl(["/ui/a", "/ui/b", "/ui/c"]), "/ui/c");
  assert.equal(warmupUrl(["/ui/a"]), "/ui/a");
});

test("API and ferrowall calls count as data; streams and assets do not", async () => {
  const { countsAsData } = await import("../src/timing.js");
  assert.equal(countsAsData("http://h:1/api/core/service/search"), true);
  assert.equal(countsAsData("http://h:1/ferrowall/menu"), true);
  assert.equal(
    countsAsData("http://h:1/api/diagnostics/cpu_usage/stream"),
    false,
  );
  assert.equal(
    countsAsData("http://h:1/api/diagnostics/traffic/stream/1"),
    false,
  );
  assert.equal(
    countsAsData("http://h:1/api/diagnostics/firewall/stream_log"),
    false,
  );
  assert.equal(countsAsData("http://h:1/ui/assets/app.js"), false);
});

test("pages that show the PHP GUI placeholder are counted, not sampled", async () => {
  const { tally } = await import("../src/timing.js");
  const a = sample("/a.php", 10, 20, null);
  const b = sample("/ui/b", null, null, null);
  const result = tally([{ sample: a }, { skipped: true }, { sample: b }]);
  assert.deepEqual(result.samples, [a, b]);
  assert.equal(result.skipped, 1);
  assert.equal(summarize(result.samples).pages, 2);
});

test("stamps give the layout and the rows in ms from the pushState", async () => {
  const { sinceStart } = await import("../src/timing.js");
  assert.deepEqual(sinceStart({ start: 1000, layout: 1037.5, rows: 1061 }), {
    layout: 37.5,
    rows: 61,
  });
  assert.deepEqual(sinceStart({ start: 1000, layout: 1040, rows: null }), {
    layout: 40,
    rows: null,
  });
  assert.deepEqual(sinceStart({ start: 1000, layout: null, rows: null }), {
    layout: null,
    rows: null,
  });
});

test("a page's first grid is looked for inside its own main", async () => {
  const { gridSelector, ROWS } = await import("../src/timing.js");
  assert.equal(
    gridSelector("/ui/cron"),
    'main[data-path="/ui/cron"] [data-grid]',
  );
  // Data rows, not the one "No results found" row, or cards.
  assert.equal(ROWS, "tbody tr:not(:has(> td[colspan])), [data-card]");
});

/**
 * Just enough of a browser for the in-page probe: the test puts the page's `main` and its
 * grid's row in by hand, then runs the observers as the browser does after a change.
 */
function fakeBrowser({ marker, grid, rows }) {
  const page = { main: null, row: null, pushed: [], events: [] };
  const observers = [];
  const frames = [];
  const gridElement = {
    querySelector: (selector) => (selector === rows ? page.row : null),
  };
  const mainElement = {
    querySelector: (selector) => (selector === grid ? gridElement : null),
  };
  const globals = {
    window: {},
    document: {
      querySelector: (selector) => (selector === marker ? page.main : null),
    },
    history: { pushState: (_state, _title, url) => page.pushed.push(url) },
    dispatchEvent: (event) => page.events.push(event.type),
    requestAnimationFrame: (callback) => frames.push(callback),
    MutationObserver: class {
      constructor(callback) {
        this.callback = callback;
        this.on = false;
        observers.push(this);
      }
      observe() {
        this.on = true;
      }
      disconnect() {
        this.on = false;
      }
    },
  };
  const saved = {};
  for (const [name, value] of Object.entries(globals)) {
    saved[name] = Object.getOwnPropertyDescriptor(globalThis, name);
    Object.defineProperty(globalThis, name, {
      value,
      configurable: true,
      writable: true,
    });
  }
  return {
    page,
    observers,
    showMain() {
      page.main = mainElement;
    },
    showRow() {
      page.row = {};
    },
    mutate() {
      for (const observer of observers) if (observer.on) observer.callback([]);
    },
    /** Runs the callbacks waiting for the next frame. */
    frame() {
      for (const callback of frames.splice(0)) callback(0);
    },
    restore() {
      for (const [name, descriptor] of Object.entries(saved)) {
        if (descriptor) Object.defineProperty(globalThis, name, descriptor);
        else delete globalThis[name];
      }
    },
  };
}

test("the in-page probe stamps the pushState, the marker and the grid's first row", async (t) => {
  const { navigateAndStamp, GRID, ROWS, markerSelector } = await import(
    "../src/timing.js"
  );
  const probe = {
    target: "/ui/cron#jobs",
    marker: markerSelector("/ui/cron"),
    grid: GRID,
    rows: ROWS,
  };
  const browser = fakeBrowser(probe);
  t.after(() => browser.restore());
  navigateAndStamp(probe);
  const { stamps } = globalThis.window.ferrowallTiming;
  assert.deepEqual(browser.page.pushed, ["/ui/cron#jobs"]);
  assert.deepEqual(browser.page.events, ["ferrowall:navigate"]);
  assert.equal(typeof stamps.start, "number");
  // A change before the page's main is there stamps nothing.
  browser.mutate();
  assert.equal(stamps.layout, null);
  // The main, its grid still without rows: the layout only.
  browser.showMain();
  browser.mutate();
  assert.ok(stamps.layout >= stamps.start);
  assert.equal(stamps.rows, null);
  const layout = stamps.layout;
  // A row: stamped, the layout kept, and the observer stops.
  browser.showRow();
  browser.mutate();
  assert.ok(stamps.rows >= layout);
  assert.equal(stamps.layout, layout);
  assert.equal(browser.observers[0].on, false);
});

test("a new probe stops the last one's observer", async (t) => {
  const { navigateAndStamp, GRID, ROWS } = await import("../src/timing.js");
  const probe = { target: "/ui/a", marker: "main", grid: GRID, rows: ROWS };
  const browser = fakeBrowser(probe);
  t.after(() => browser.restore());
  navigateAndStamp(probe);
  navigateAndStamp({ ...probe, target: "/ui/b" });
  assert.deepEqual(
    browser.observers.map((observer) => observer.on),
    [false, true],
  );
});

test("a hash tab of the page shown, with nothing to change, is stamped at the next frame", async (t) => {
  const { navigateAndStamp, GRID, ROWS } = await import("../src/timing.js");
  const probe = { target: "/a.php#b", marker: "main", grid: GRID, rows: ROWS };
  const browser = fakeBrowser(probe);
  t.after(() => browser.restore());
  browser.showMain();
  navigateAndStamp(probe);
  const { stamps } = globalThis.window.ferrowallTiming;
  // Not at the pushState itself: a render the navigation starts may still be due.
  assert.equal(stamps.layout, null);
  browser.frame();
  assert.ok(stamps.layout >= stamps.start);
});
