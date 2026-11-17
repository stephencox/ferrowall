#!/usr/bin/env node
// Sends a set of API calls to the stock GUI and to ferrowall and compares the answers.
//
//   PARITY_USER=… PARITY_PASS=… node bin/api.mjs --set sets/reads.json --php <url> --rust <url> --out <dir>
//       [--side php|rust|both] [--verify-config <verified config.xml>] [--ssh-port 10022]
//       [--api-key-file <file holding key:secret>]
//
// A call is [method, path, body?, {client}?]; client "anonymous" sends it without a session
// and "apikey" with the API key, else it goes with the signed-in session.
//
// --side php or rust only sends the calls to one side (to read config.xml between two runs).
// Sets that save must run with --verify-config: afterwards the guest's config.xml has to equal
// the verified copy, apart from the revision and persisted_at stamps.
// Exit status 0 means every answer matched (or, for one side, every call was answered).
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";
import { compareAnswers } from "../src/api-compare.js";
import {
  comparableConfig,
  connect,
  fetchConfig,
  mayWrite,
} from "../src/api.js";
import { API_LIVE } from "../src/masks.js";

const { values: args } = parseArgs({
  options: {
    set: { type: "string" },
    php: { type: "string", default: "http://127.0.0.1:10440" },
    rust: { type: "string", default: "http://127.0.0.1:10443" },
    out: { type: "string" },
    side: { type: "string", default: "both" },
    "verify-config": { type: "string" },
    "ssh-port": { type: "string", default: "10022" },
    "api-key-file": { type: "string" },
  },
});
const user = process.env.PARITY_USER;
const pass = process.env.PARITY_PASS;
if (
  !args.set ||
  !args.out ||
  !user ||
  !pass ||
  !["php", "rust", "both"].includes(args.side)
) {
  console.error(
    "usage: PARITY_USER=… PARITY_PASS=… node bin/api.mjs --set <file> --out <dir> [--side php|rust|both] [--verify-config <file>]",
  );
  process.exit(2);
}

const calls = JSON.parse(readFileSync(args.set, "utf8"));
if (mayWrite(calls) && !args["verify-config"]) {
  console.error(
    `${args.set} has POSTs that may save config: run it with --verify-config <verified config.xml>`,
  );
  process.exit(2);
}
const sides = args.side === "both" ? ["php", "rust"] : [args.side];
const { chromium } = await import("playwright");
const browser = await chromium.launch(
  process.env.PARITY_CHROME
    ? { executablePath: process.env.PARITY_CHROME }
    : {},
);
// One API key serves both GUIs: they read the same config.xml.
const apiKey = args["api-key-file"]
  ? readFileSync(args["api-key-file"], "utf8").trim()
  : undefined;
const clients = {};
for (const side of sides)
  clients[side] = await connect(
    side,
    args[side].replace(/\/$/, ""),
    user,
    pass,
    browser,
    apiKey,
  );

const lines = [];
let matched = 0;
for (const [index, [method, path, body, options]] of calls.entries()) {
  const answers = {};
  for (const side of sides) {
    answers[side] = await clients[side](method, path, body, options);
    mkdirSync(join(args.out, side), { recursive: true });
    writeFileSync(join(args.out, side, `${index}.json`), answers[side].text);
  }
  if (sides.length === 1) {
    lines.push(`SENT ${method} ${path}`);
    continue;
  }
  const differences = compareAnswers(
    answers.php,
    answers.rust,
    API_LIVE[path.split("?")[0]] ?? {},
  );
  if (differences.length === 0) matched += 1;
  lines.push(
    `${differences.length ? "DIFF" : "OK  "} ${method} ${path}`,
    ...differences.map((line) => `      ${line}`),
  );
}
await browser.close();

let configClean = true;
if (args["verify-config"]) {
  const now = comparableConfig(
    fetchConfig({ host: "127.0.0.1", port: args["ssh-port"], user, pass }),
  );
  configClean =
    now === comparableConfig(readFileSync(args["verify-config"], "utf8"));
  lines.push(
    `config.xml ${configClean ? "matches" : "DIFFERS FROM"} ${args["verify-config"]}`,
  );
}
const summary =
  sides.length === 2
    ? `calls: ${calls.length} ok: ${matched}`
    : `calls: ${calls.length} sent to ${sides[0]}`;
const report = [summary, ...lines].join("\n") + "\n";
mkdirSync(args.out, { recursive: true });
writeFileSync(join(args.out, "report.txt"), report);
process.stdout.write(report);
process.exit(
  (sides.length === 1 || matched === calls.length) && configClean ? 0 : 1,
);
