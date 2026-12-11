import assert from "node:assert/strict";
import { test } from "node:test";
import { contextOptions } from "../src/context.js";

test("a browser context trusts only valid certificates by default", () => {
  assert.deepEqual(contextOptions({}), {});
  assert.deepEqual(contextOptions({ PARITY_INSECURE: "" }), {});
});

test("PARITY_INSECURE=1 accepts a box's self-signed certificate", () => {
  assert.deepEqual(contextOptions({ PARITY_INSECURE: "1" }), {
    ignoreHTTPSErrors: true,
  });
});

test("the options keep what the caller gives", () => {
  assert.deepEqual(
    contextOptions({ PARITY_INSECURE: "1" }, { viewport: { width: 1 } }),
    { viewport: { width: 1 }, ignoreHTTPSErrors: true },
  );
});
