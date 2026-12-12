#!/usr/bin/env node
// Screenshots of ferrowall's pages: 1440x1000 and 390x844, light and dark.
//
//   PARITY_USER=… PARITY_PASS=… node bin/shots.mjs --rust <url> --out <dir> [--only <url> ... | --except <url> ...]
//
// Files are named <slug>-<width>-<scheme>.png. Exit status 0 means every shot was taken.
import { mkdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { contextOptions } from "../src/context.js";
import { open } from "../src/phone.js";
import { selectPages } from "../src/select.js";
import { login } from "../src/session.js";
import { SCHEMES, SHOT_SIZES, shotName } from "../src/shots.js";

const here = dirname(fileURLToPath(import.meta.url));
const PAGES = JSON.parse(readFileSync(join(here, "../pages.json"), "utf8"));

const { values: args } = parseArgs({
  options: {
    rust: { type: "string" },
    out: { type: "string" },
    only: { type: "string", multiple: true },
    except: { type: "string", multiple: true },
  },
});

for (const name of ["rust", "out"]) {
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
    `${message}\nusage: node bin/shots.mjs --rust <url> --out <dir> [--only <url> ... | --except <url> ...]`,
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
  const { pages } = selectPages(PAGES, args.only ?? [], args.except ?? []);
  mkdirSync(args.out, { recursive: true });
  let failed = 0;
  let taken = 0;
  for (const colorScheme of SCHEMES) {
    const context = await browser.newContext(
      contextOptions(process.env, { colorScheme }),
    );
    const page = await context.newPage();
    try {
      await login(page, "rust", base, user, pass);
    } catch (error) {
      console.error(error.message);
      await browser.close();
      return 1;
    }
    for (const { url } of pages) {
      for (const size of SHOT_SIZES) {
        try {
          await open(page, base, url, size);
          await page.screenshot({
            path: join(args.out, shotName(url, size.width, colorScheme)),
          });
          taken += 1;
        } catch (error) {
          failed += 1;
          console.log(
            `${url} ${size.width} ${colorScheme}: ${error.message.split("\n")[0]}`,
          );
        }
      }
    }
    await context.close();
  }
  await browser.close();
  console.log(`shots: ${taken} taken${failed ? `, ${failed} FAILED` : ""}`);
  return failed ? 1 : 0;
}
