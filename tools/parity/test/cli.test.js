import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const bin = new URL("../bin/parity.mjs", import.meta.url).pathname;

test("--only with a page that is not in pages.json is refused", () => {
  const out = mkdtempSync(join(tmpdir(), "parity-"));
  const run = spawnSync(
    process.execPath,
    [
      bin,
      "--php",
      "http://127.0.0.1:1",
      "--rust",
      "http://127.0.0.1:1",
      "--out",
      out,
      "--only",
      "/ui/no/such/page",
    ],
    {
      env: { ...process.env, PARITY_USER: "user", PARITY_PASS: "pass" },
      encoding: "utf8",
    },
  );
  assert.equal(run.status, 2);
  assert.match(run.stderr, /not in pages\.json: \/ui\/no\/such\/page/);
});

test("--except with a page that is not in pages.json is refused", () => {
  const out = mkdtempSync(join(tmpdir(), "parity-"));
  const run = spawnSync(
    process.execPath,
    [
      bin,
      "--php",
      "http://127.0.0.1:1",
      "--rust",
      "http://127.0.0.1:1",
      "--out",
      out,
      "--except",
      "/ui/no/such/page",
    ],
    {
      env: { ...process.env, PARITY_USER: "user", PARITY_PASS: "pass" },
      encoding: "utf8",
    },
  );
  assert.equal(run.status, 2);
  assert.match(run.stderr, /not in pages\.json: \/ui\/no\/such\/page/);
});
