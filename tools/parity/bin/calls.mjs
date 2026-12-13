#!/usr/bin/env node
// Times every server call ferrowall's pages make, at 1440x1000: loads each page, waits for the
// network to go idle (15 s cap) and records each finished /api/ request with the time between
// its request start and response end. A guard aborts every request that is not a read, so the
// run is safe on a real gateway; those requests are listed.
//
//   PARITY_USER=… PARITY_PASS=… node bin/calls.mjs --rust <url> --out <file.json> [--only <url> ... | --except <url> ...]
//
// Exit status 0 whatever the numbers; judging them is the caller's.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { summarizeCalls } from "../src/calls.js";
import { contextOptions } from "../src/context.js";
import { DESKTOP } from "../src/phone.js";
import { guardReads } from "../src/reads.js";
import { selectPages } from "../src/select.js";
import { login } from "../src/session.js";

const here = dirname(fileURLToPath(import.meta.url));
const PAGES = JSON.parse(readFileSync(join(here, "../pages.json"), "utf8"));
const CAP_MS = 15000;
const SLOW_MS = 300;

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
    `${message}\nusage: node bin/calls.mjs --rust <url> --out <file.json> [--only <url> ... | --except <url> ...]`,
  );
  process.exit(2);
}

/** Collects the finished /api/ requests of `page` into `finished`. */
function watchCalls(page, finished) {
  page.on("requestfinished", (request) => {
    if (new URL(request.url()).pathname.startsWith("/api/"))
      finished.push(request);
  });
}

/** `{method, path, ms}` of a finished request, or null when its timing is not available. */
function record(request) {
  const timing = request.timing();
  if (timing.requestStart < 0 || timing.responseEnd < 0) return null;
  const { pathname, search } = new URL(request.url());
  return {
    method: request.method(),
    path: pathname + search,
    ms: timing.responseEnd - timing.requestStart,
  };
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
    if (urls.length === 0) {
      console.error("no ferrowall pages selected");
      return 1;
    }
    const finished = [];
    watchCalls(page, finished);
    const records = [];
    for (const url of urls) {
      finished.length = 0;
      try {
        await page.goto(base + url, { waitUntil: "load" });
        await page.waitForLoadState("networkidle", { timeout: CAP_MS });
      } catch (error) {
        console.error(`${url}: ${error.message.split("\n")[0]}`);
      }
      for (const request of finished) {
        const one = record(request);
        if (one) records.push({ page: url, ...one });
      }
    }
    report(base, records, guard.blocked);
    return 0;
  } finally {
    await browser.close();
  }
}

function report(base, records, blocked) {
  const summary = summarizeCalls(records);
  writeFileSync(
    args.out,
    `${JSON.stringify({ when: new Date().toISOString(), base, records, summary, blocked }, null, 2)}\n`,
  );
  for (const call of summary.filter(({ median }) => median >= SLOW_MS))
    console.log(
      `slow: ${Math.round(call.median)} ms ${call.method} ${call.path} (${call.count}×, e.g. ${call.pages[0]})`,
    );
  console.log(`blocked: ${blocked.length}`);
  for (const request of blocked) console.log(`blocked: ${request}`);
}
