#!/usr/bin/env node
// Times ferrowall's pages inside the SPA at 1440x1000: until the layout shows, until the data
// is in, and until a grid is back on a revisit. It only navigates and waits.
//
//   PARITY_USER=… PARITY_PASS=… node bin/timing.mjs --rust <url> --out <file.json> [--only <url> ... | --except <url> ...]
//
// Exit status 0 whatever the numbers; judging them is the caller's.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { contextOptions } from "../src/context.js";
import { DESKTOP, isSpaUrl } from "../src/phone.js";
import { selectPages } from "../src/select.js";
import { login } from "../src/session.js";
import { LAYOUT_TARGET, REVISIT_TARGET, summarize } from "../src/timing.js";

const here = dirname(fileURLToPath(import.meta.url));
const PAGES = JSON.parse(readFileSync(join(here, "../pages.json"), "utf8"));
const CAP_MS = 15000;
const QUIET_MS = 500;
const ROWS = "[data-grid] tbody tr, [data-card]";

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

/** Counts requests to the API in flight, and when the last one finished. */
function watchApi(page) {
  const state = { inflight: 0, lastDone: 0 };
  const isApi = (request) => /\/(api|ferrowall)\//.test(request.url());
  const done = (request) => {
    if (!isApi(request)) return;
    state.inflight -= 1;
    state.lastDone = performance.now();
  };
  page.on("request", (request) => {
    if (isApi(request)) state.inflight += 1;
  });
  page.on("requestfinished", done);
  page.on("requestfailed", done);
  return state;
}

/** Moves inside the SPA, as a menu link does, and returns when it started. */
async function go(page, url) {
  const start = performance.now();
  await page.evaluate((target) => {
    history.pushState(null, "", target);
    dispatchEvent(new Event("ferrowall:navigate"));
  }, url);
  return start;
}

/** Waits for `main` to show `path`; ms from `start`, or null on the cap. */
async function layout(page, path, start) {
  try {
    await page.waitForSelector(`main[data-path="${path}"]`, {
      timeout: CAP_MS,
    });
    return performance.now() - start;
  } catch {
    return null;
  }
}

/** Waits for the data: no API call in flight for QUIET_MS and no spinner. */
async function data(page, api, start, shown) {
  const loading = 'main [role=progressbar][aria-label="Loading"]';
  let calm = performance.now();
  while (performance.now() - start < CAP_MS) {
    const busy = api.inflight > 0 || (await page.locator(loading).count()) > 0;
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
  const context = await browser.newContext({
    ...contextOptions(process.env),
    viewport: DESKTOP,
  });
  const page = await context.newPage();
  try {
    await login(page, "rust", base, user, pass);
  } catch (error) {
    console.error(error.message);
    await browser.close();
    return 1;
  }
  const urls = selectPages(PAGES, args.only ?? [], args.except ?? [])
    .pages.map(({ url }) => url)
    .filter(isSpaUrl);
  await page.goto(`${base}/ui/`, { waitUntil: "load" });
  const api = watchApi(page);
  const samples = [];
  for (const [index, url] of urls.entries()) {
    const path = new URL(url, "http://host").pathname;
    const sample = { url, layout: null, data: null, revisit: null };
    samples.push(sample);
    try {
      const start = await go(page, url);
      sample.layout = await layout(page, path, start);
      sample.data = await data(page, api, start, sample.layout);
      const first = page.locator("[data-grid]").first();
      const hasRows =
        sample.data !== null && (await first.locator(ROWS).count()) > 0;
      const away = urls[index + 1] ?? urls[index - 1];
      if (hasRows && away) {
        const other = await go(page, away);
        await layout(page, new URL(away, "http://host").pathname, other);
        await data(page, api, other, null);
        const back = await go(page, url);
        try {
          await page
            .locator("[data-grid]")
            .first()
            .locator(ROWS)
            .first()
            .waitFor({ timeout: CAP_MS });
          sample.revisit = performance.now() - back;
        } catch {
          sample.revisit = null;
        }
      }
    } catch (error) {
      console.error(`${url}: ${error.message.split("\n")[0]}`);
    }
  }
  await browser.close();
  const summary = summarize(samples);
  writeFileSync(args.out, `${JSON.stringify({ samples, summary }, null, 2)}\n`);
  const ms = (value) => (value === null ? "n/a" : Math.round(value));
  console.log(
    `timing: ${summary.pages} pages; layout p95 ${ms(summary.layout.p95)} ms (target ${LAYOUT_TARGET}); data p95 ${ms(summary.data.p95)} ms; revisit p95 ${ms(summary.revisit.p95)} ms (target ${REVISIT_TARGET})`,
  );
  for (const { url, what, ms: took } of summary.over)
    console.log(`over: ${url} ${what} ${ms(took)} ms`);
  return 0;
}
