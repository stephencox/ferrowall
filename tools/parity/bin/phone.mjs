#!/usr/bin/env node
// Checks ferrowall's pages on a 390x844 phone: no sideways scroll, grids as cards, and every
// field of the desktop Edit dialog in the phone's.
//
//   PARITY_USER=… PARITY_PASS=… node bin/phone.mjs --rust <url> [--only <url> ... | --except <url> ...]
//
// Exit status 0 means every page passed. Notes (a page whose Edit dialog could not be looked
// at, as a read-only grid has none) are listed after the problems and fail nothing.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { contextOptions } from "../src/context.js";
import { collect, phoneNotes, phoneProblems } from "../src/phone.js";
import { selectPages } from "../src/select.js";
import { login } from "../src/session.js";

const here = dirname(fileURLToPath(import.meta.url));
const PAGES = JSON.parse(readFileSync(join(here, "../pages.json"), "utf8"));

const { values: args } = parseArgs({
  options: {
    rust: { type: "string" },
    only: { type: "string", multiple: true },
    except: { type: "string", multiple: true },
  },
});

if (!args.rust) usage("--rust is required");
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
    `${message}\nusage: node bin/phone.mjs --rust <url> [--only <url> ... | --except <url> ...]`,
  );
  process.exit(2);
}

async function run() {
  const { chromium } = await import("playwright");
  const browser = await chromium.launch(
    process.env.PARITY_CHROME
      ? { executablePath: process.env.PARITY_CHROME }
      : {},
  );
  const base = args.rust.replace(/\/$/, "");
  const context = await browser.newContext(contextOptions(process.env));
  const page = await context.newPage();
  try {
    await login(page, "rust", base, user, pass);
  } catch (error) {
    console.error(error.message);
    await browser.close();
    return 1;
  }
  const { pages } = selectPages(PAGES, args.only ?? [], args.except ?? []);
  let failed = 0;
  let skipped = 0;
  const notes = [];
  for (const { url } of pages) {
    let problems;
    try {
      const snapshot = await collect(page, base, url);
      if (!snapshot) {
        skipped += 1;
        continue;
      }
      problems = phoneProblems(snapshot);
      for (const note of phoneNotes(snapshot)) notes.push(`${url}: ${note}`);
    } catch (error) {
      problems = [`check failed: ${error.message.split("\n")[0]}`];
    }
    if (problems.length) {
      failed += 1;
      console.log(`${url}: ${problems.join(", ")}`);
    }
  }
  await browser.close();
  for (const note of notes) console.log(`notes: ${note}`);
  console.log(`skipped (not ferrowall pages): ${skipped}`);
  console.log(failed ? `phone: FAILED (${failed} pages)` : "phone: ok");
  return failed ? 1 : 0;
}
