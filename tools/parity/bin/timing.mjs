#!/usr/bin/env node
// Times ferrowall's pages inside the SPA at 1440x1000: until the layout shows, until the data
// is in, and until a grid is back on a revisit. It only navigates and waits. The layout and
// the revisit are stamped inside the page (`navigateAndStamp`); the data is timed from here.
//
//   PARITY_USER=… PARITY_PASS=… node bin/timing.mjs --rust <url> --out <file.json> [--only <url> ... | --except <url> ...]
//
// Exit status 0 whatever the numbers; judging them is the caller's.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { contextOptions } from "../src/context.js";
import { DESKTOP, quiet } from "../src/phone.js";
import { guardReads } from "../src/reads.js";
import { selectPages } from "../src/select.js";
import { login } from "../src/session.js";
import {
  countsAsData,
  flightTracker,
  GRID,
  gridSelector,
  LAYOUT_TARGET,
  markerPath,
  markerSelector,
  navigateAndStamp,
  REVISIT_TARGET,
  ROWS,
  sinceStart,
  summarize,
  tally,
  warmupUrl,
} from "../src/timing.js";

const here = dirname(fileURLToPath(import.meta.url));
const PAGES = JSON.parse(readFileSync(join(here, "../pages.json"), "utf8"));
const CAP_MS = 15000;
const QUIET_MS = 500;

const { values: args } = parseArgs({
  options: {
    rust: { type: "string" },
    out: { type: "string" },
    only: { type: "string", multiple: true },
    except: { type: "string", multiple: true },
  },
});

if (!args.rust) usage("--rust is required");
if (!args.out) usage("--out is required");
const user = process.env.PARITY_USER;
const pass = process.env.PARITY_PASS;
if (!user || !pass) usage("set PARITY_USER and PARITY_PASS");
const unknown = [...(args.only ?? []), ...(args.except ?? [])].filter(
  (url) => !PAGES.includes(url),
);
if (unknown.length) usage(`not in pages.json: ${unknown.join(", ")}`);
process.exit(await run());

function usage(message) {
  console.error(
    `${message}\nusage: node bin/timing.mjs --rust <url> --out <file.json> [--only <url> ... | --except <url> ...]`,
  );
  process.exit(2);
}

/** Tracks the API requests in flight and when the last one finished. */
function watchApi(page) {
  const flight = flightTracker();
  const isApi = (request) => countsAsData(request.url());
  page.on("request", (request) => {
    if (isApi(request)) flight.start(request);
  });
  page.on("requestfinished", (request) => {
    if (isApi(request)) flight.end(request);
  });
  page.on("requestfailed", (request) => {
    if (isApi(request)) flight.end(request);
  });
  return flight;
}

/**
 * Moves inside the SPA, as a menu link does, with the page stamping what it shows; returns
 * when it started, on this side's clock, for the data.
 */
async function go(page, url) {
  const start = performance.now();
  await page.evaluate(navigateAndStamp, {
    target: url,
    marker: markerSelector(markerPath(url)),
    grid: GRID,
    rows: ROWS,
  });
  return start;
}

/**
 * Waits for the page's stamp of the last `go`, `layout` or `rows`; ms from its pushState, or
 * null on the cap.
 */
async function stamped(page, which) {
  try {
    await page.waitForFunction(
      (key) => window.ferrowallTiming.stamps[key] !== null,
      which,
      { timeout: CAP_MS },
    );
  } catch {
    return null;
  }
  const stamps = await page.evaluate(() => window.ferrowallTiming.stamps);
  return sinceStart(stamps)[which];
}

/** Waits for the data: no API call in flight for QUIET_MS and no spinner. */
async function data(page, api, start, shown) {
  const loading = 'main [role=progressbar][aria-label="Loading"]';
  let calm = performance.now();
  while (performance.now() - start < CAP_MS) {
    const busy = api.busy || (await page.locator(loading).count()) > 0;
    const now = performance.now();
    if (busy) calm = now;
    else if (now - calm >= QUIET_MS)
      return Math.max(api.lastDone, start + (shown ?? 0)) - start;
    await page.waitForTimeout(25);
  }
  return null;
}

async function run() {
  const { chromium } = await import("playwright");
  const browser = await chromium.launch(
    process.env.PARITY_CHROME
      ? { executablePath: process.env.PARITY_CHROME }
      : {},
  );
  const base = args.rust.replace(/\/$/, "");
  try {
    const context = await browser.newContext({
      ...contextOptions(process.env),
      viewport: DESKTOP,
    });
    const page = await context.newPage();
    try {
      await login(page, "rust", base, user, pass);
    } catch (error) {
      console.error(error.message);
      return 1;
    }
    const guard = guardReads(page);
    const urls = selectPages(
      PAGES,
      args.only ?? [],
      args.except ?? [],
    ).pages.map(({ url }) => url);
    const api = watchApi(page);
    if (urls.length === 0) {
      console.error("no ferrowall pages selected");
      return 1;
    }
    await page.goto(base + warmupUrl(urls), { waitUntil: "load" });
    await quiet(page);
    const outcomes = [];
    for (const [index, url] of urls.entries()) {
      const sample = { url, layout: null, data: null, revisit: null };
      try {
        if (!(await measurePage(page, api, urls, index, sample))) {
          outcomes.push({ skipped: true });
          continue;
        }
      } catch (error) {
        console.error(`${url}: ${error.message.split("\n")[0]}`);
      }
      outcomes.push({ sample });
    }
    report(tally(outcomes), guard.blocked);
    return 0;
  } finally {
    await browser.close();
  }
}

/** Fills `sample` for page number `index` of `urls`; false for a PHP GUI placeholder page. */
async function measurePage(page, api, urls, index, sample) {
  const url = urls[index];
  const start = await go(page, url);
  sample.layout = await stamped(page, "layout");
  sample.data = await data(page, api, start, sample.layout);
  if (
    sample.layout !== null &&
    (await page.locator("main [data-php-gui]").count())
  )
    return false;
  const first = page.locator(gridSelector(markerPath(url))).first();
  const hasRows =
    sample.data !== null && (await first.locator(ROWS).count()) > 0;
  const away = urls[index + 1] ?? urls[index - 1];
  if (!hasRows || !away) return true;
  const other = await go(page, away);
  await stamped(page, "layout");
  await data(page, api, other, null);
  const back = await go(page, url);
  // Rows of this page's own grid: the away page's may still be mounted.
  sample.revisit = await stamped(page, "rows");
  // The refetch must not bleed into the next page's data sample.
  await data(page, api, back, null);
  return true;
}

function report({ samples, skipped }, blocked) {
  const summary = summarize(samples);
  writeFileSync(
    args.out,
    `${JSON.stringify({ samples, skipped, summary }, null, 2)}\n`,
  );
  const ms = (value) => (value === null ? "n/a" : Math.round(value));
  console.log(
    `timing: ${summary.pages} pages; layout p95 ${ms(summary.layout.p95)} ms (target ${LAYOUT_TARGET}); data p95 ${ms(summary.data.p95)} ms; revisit p95 ${ms(summary.revisit.p95)} ms (target ${REVISIT_TARGET})`,
  );
  for (const { url, what, ms: took } of summary.over)
    console.log(`over: ${url} ${what} ${ms(took)} ms`);
  console.log(`skipped (PHP GUI): ${skipped}`);
  console.log(`blocked: ${blocked.length}`);
  for (const request of blocked) console.log(`blocked: ${request}`);
}
