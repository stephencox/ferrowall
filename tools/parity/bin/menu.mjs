#!/usr/bin/env node
// Compares the menu a person sees in the stock GUI's sidebar with ferrowall's, signed in to
// both as the same user.
//
//   PARITY_USER=… PARITY_PASS=… node bin/menu.mjs --php <url> --rust <url> [--page /ui/…]
//
// Exit status 0 means the two menus have the same entries, names, URLs and order.
import { chromium } from "playwright";
import { parseArgs } from "node:util";
import { contextOptions } from "../src/context.js";
import { compareMenus, readMenu } from "../src/menu.js";
import { login } from "../src/session.js";

const { values: args } = parseArgs({
  options: {
    php: { type: "string", default: "http://127.0.0.1:10440" },
    rust: { type: "string", default: "http://127.0.0.1:10443" },
    page: { type: "string", default: "/ui/core/firmware" },
  },
});
const user = process.env.PARITY_USER;
const pass = process.env.PARITY_PASS;
if (!user || !pass) {
  console.error("PARITY_USER and PARITY_PASS must be set");
  process.exit(2);
}

const browser = await chromium.launch({
  executablePath: process.env.PARITY_CHROME || undefined,
});
const menus = {};
try {
  for (const [side, base] of [
    ["php", args.php],
    ["rust", args.rust],
  ]) {
    const page = await (await browser.newContext(contextOptions())).newPage();
    await login(page, side, base, user, pass);
    await page.goto(base + args.page, { waitUntil: "networkidle" });
    menus[side] = await readMenu(page, side);
    if (menus[side].length === 0)
      throw new Error(`${side}: no menu entries read`);
  }
} finally {
  await browser.close();
}
const differences = compareMenus(menus.php, menus.rust);
console.log(
  `${user}: stock ${menus.php.length} entries, ferrowall ${menus.rust.length}, ${differences.length} differences`,
);
for (const difference of differences) console.log(`  ${difference}`);
process.exit(differences.length === 0 ? 0 : 1);
