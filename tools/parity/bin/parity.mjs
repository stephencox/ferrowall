#!/usr/bin/env node
// Compares every menu page of ferrowall with the stock OPNsense GUI.
//
//   PARITY_USER=… PARITY_PASS=… node bin/parity.mjs --php <url> --rust <url> --out <dir>
//     [--only <url> ... | --except <url> ...]
// --only runs those pages alone, without the linked files; --except runs every other page,
// with them.
//   node bin/parity.mjs --self-check <dir>/sigs.jsonl
//
// Exit status 0 means every page (and file) matched.
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { capture } from "../src/capture.js";
import { contextOptions } from "../src/context.js";
import { compare, normalise } from "../src/compare.js";
import { selectPages } from "../src/select.js";
import { login } from "../src/session.js";
import {
  BACKEND_IDLE,
  LIVE_FIELD_VALUES,
  PLACEHOLDER_OPTIONS,
  SHELL_API,
} from "../src/masks.js";

const here = dirname(fileURLToPath(import.meta.url));
const PAGES = JSON.parse(readFileSync(join(here, "../pages.json"), "utf8"));
const FILES = JSON.parse(readFileSync(join(here, "../files.json"), "utf8"));

const { values: args } = parseArgs({
  options: {
    php: { type: "string" },
    rust: { type: "string" },
    out: { type: "string" },
    only: { type: "string", multiple: true },
    except: { type: "string", multiple: true },
    "self-check": { type: "string" },
  },
});

if (args["self-check"]) process.exit(selfCheck(args["self-check"]));
for (const name of ["php", "rust", "out"]) {
  if (!args[name]) usage(`--${name} is required`);
}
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
    `${message}\nusage: node bin/parity.mjs --php <url> --rust <url> --out <dir> [--only <url> ... | --except <url> ...]`,
  );
  process.exit(2);
}

/** Pairs each page's two signatures, in menu order, and writes the report. */
function judge(pages, signatures) {
  const lines = [];
  let ok = 0;
  let notCaptured = 0;
  let serverRendered = 0;
  let previousRustApi = [];
  pages.forEach(({ key, url }) => {
    const php = signatures.get(`${key}/php`) ?? null;
    const rust = signatures.get(`${key}/rust`) ?? null;
    const result = compare(php, rust, {
      url,
      previousRustApi,
      liveValues: LIVE_FIELD_VALUES[url] ?? [],
    });
    if (php && rust) previousRustApi = rust.api;
    if (result.serverRendered) serverRendered += 1;
    if (result.ok) ok += 1;
    else if (result.reasons[0] === "NOT CAPTURED") notCaptured += 1;
    if (!result.ok)
      lines.push(
        `${key} ${url} ${result.reasons[0] === "NOT CAPTURED" ? "NOT CAPTURED" : "DIFF"}`,
        ...result.reasons.slice(0, 12).map((reason) => `   ${reason}`),
      );
  });
  const diff = pages.length - ok - notCaptured;
  const summary =
    `pages: ${pages.length} ok: ${ok} diff: ${diff} not captured: ${notCaptured}` +
    ` | server-rendered PHP pages where the SPA reads over the API: ${serverRendered}`;
  return { summary, lines, clean: diff === 0 && notCaptured === 0 };
}

async function run() {
  const { chromium } = await import("playwright");
  const browser = await chromium.launch(
    process.env.PARITY_CHROME
      ? { executablePath: process.env.PARITY_CHROME }
      : {},
  );
  const tabs = {};
  const bases = {
    php: args.php.replace(/\/$/, ""),
    rust: args.rust.replace(/\/$/, ""),
  };
  let signedIn = true;
  for (const side of ["php", "rust"]) {
    const context = await browser.newContext(
      contextOptions(process.env, { viewport: { width: 1440, height: 1000 } }),
    );
    tabs[side] = await context.newPage();
    try {
      await login(tabs[side], side, bases[side], user, pass);
    } catch (error) {
      console.error(error.message);
      signedIn = false;
    }
  }
  const { pages, files: withFiles } = selectPages(
    PAGES,
    args.only ?? [],
    args.except ?? [],
  );
  mkdirSync(args.out, { recursive: true });
  const signatures = new Map();
  const jsonl = [];
  for (const { key, url } of pages) {
    // One side after the other: both GUIs drive the same backend, and a page that starts work
    // (the firmware update check) must not find the other GUI's run in progress.
    const pair = [];
    for (const side of signedIn ? ["php", "rust"] : []) {
      pair.push(await capture(tabs[side], side, bases[side], url, key));
      if (BACKEND_IDLE[url])
        await waitForIdle(tabs.php, bases.php, BACKEND_IDLE[url]);
    }
    for (const sig of pair.filter(Boolean)) {
      signatures.set(`${key}/${sig.side}`, sig);
      jsonl.push(JSON.stringify(sig));
    }
    await tabs.php.waitForTimeout(800);
  }
  const files =
    signedIn && withFiles
      ? await compareFiles(tabs, bases)
      : { lines: [], clean: true, summary: "" };
  await browser.close();
  const pagesReport = judge(pages, signatures);
  writeFileSync(join(args.out, "sigs.jsonl"), `${jsonl.join("\n")}\n`);
  const report = `${[
    pagesReport.summary,
    files.summary,
    ...pagesReport.lines,
    ...files.lines,
  ]
    .filter(Boolean)
    .join("\n")}\n`;
  writeFileSync(join(args.out, "report.txt"), report);
  process.stdout.write(report);
  return pagesReport.clean && files.clean ? 0 : 1;
}

/** Polls an API (with the stock GUI's session) until the work a page started is done. */
async function waitForIdle(page, base, { path, busy }) {
  const deadline = Date.now() + 180000;
  while (Date.now() < deadline) {
    const answer = await page.request
      .get(base + path)
      .then((response) => response.json())
      .catch(() => ({}));
    if (!busy(answer)) return;
    await page.waitForTimeout(2000);
  }
  throw new Error(`${path} still busy after 180 s`);
}

/** Files a page links to rather than shows (the logo picture): the same bytes from both. */
async function compareFiles(tabs, bases) {
  const lines = [];
  let ok = 0;
  for (const url of FILES) {
    const [php, rust] = await Promise.all(
      ["php", "rust"].map(async (side) => {
        const response = await tabs[side].request.get(bases[side] + url);
        const body = await response.body();
        return {
          status: response.status(),
          type: response.headers()["content-type"] ?? "",
          sha: createHash("sha256").update(body).digest("hex"),
        };
      }),
    );
    const same =
      php.status === rust.status &&
      php.type === rust.type &&
      php.sha === rust.sha;
    if (same) ok += 1;
    else
      lines.push(
        `${url} FILE DIFF`,
        `   PHP ${php.status} ${php.type} ${php.sha}`,
        `   ferrowall ${rust.status} ${rust.type} ${rust.sha}`,
      );
  }
  return {
    summary: `files: ${FILES.length} ok: ${ok}`,
    lines,
    clean: ok === FILES.length,
  };
}

/**
 * The negative control: for every page that matched, four changes to ferrowall's signature
 * that a person would notice. Each must turn the page into a difference.
 */
function selfCheck(file) {
  const signatures = new Map();
  for (const line of readFileSync(file, "utf8").split("\n").filter(Boolean)) {
    const sig = JSON.parse(line);
    signatures.set(`${sig.key}/${sig.side}`, sig);
  }
  const pages = PAGES.map((url, key) => ({ key: String(key), url }));
  const mutations = {
    "a heading or label gone": (php, rust) => {
      const text = [...php.heads, ...php.labels]
        .map(normalise)
        .find((piece) => piece.length > 3);
      if (!text) return null;
      const strip = (value) => normalise(value).split(text).join("");
      return {
        ...rust,
        text: strip(rust.text),
        selects: rust.selects.map((select) => ({
          ...select,
          selected: (select.selected ?? []).map(strip),
        })),
      };
    },
    "a dropdown option gone": (php, rust) => {
      const option = php.selects
        .flatMap((select) => select.options.map(normalise))
        .find((value) => value.length > 3 && !PLACEHOLDER_OPTIONS.has(value));
      if (!option) return null;
      const keep = (value) => normalise(value) !== option;
      return {
        ...rust,
        text: normalise(rust.text).split(option).join(""),
        selects: rust.selects.map((select) => ({
          ...select,
          options: select.options.filter(keep),
          selected: (select.selected ?? []).filter(keep),
        })),
      };
    },
    "an extra box ticked": (_php, rust) => ({
      ...rust,
      checked: [...rust.checked, { row: "parity self-check", own: "" }],
    }),
    "the page left blank": (php, rust) => {
      // A stock page that shows nothing either (a redirect) has nothing a blank page could lose.
      if (
        !/[a-z]/i.test(php.text) &&
        php.api.every((call) => SHELL_API.php.includes(call))
      )
        return null;
      const blank = {
        text: "",
        heads: [],
        tabs: [],
        th: [],
        labels: [],
        buttons: [],
        selects: [],
        values: [],
        checked: [],
      };
      return { ...rust, ...blank, rowsOn: 0, rowsOff: 0, api: [] };
    },
  };
  let applied = 0;
  const missed = [];
  let previousRustApi = [];
  for (const { key, url } of pages) {
    const php = signatures.get(`${key}/php`);
    const rust = signatures.get(`${key}/rust`);
    if (!php || !rust) continue;
    const context = { url, previousRustApi };
    previousRustApi = rust.api;
    if (!compare(php, rust, context).ok) continue;
    for (const [name, mutate] of Object.entries(mutations)) {
      const changed = mutate(php, rust);
      if (!changed) continue;
      applied += 1;
      if (compare(php, changed, context).ok)
        missed.push(`${key} ${url}: ${name} went unnoticed`);
    }
  }
  console.log(
    `self-check: ${applied} changes, ${applied - missed.length} detected`,
  );
  for (const line of missed) console.log(`   ${line}`);
  return applied > 0 && missed.length === 0 ? 0 : 1;
}
