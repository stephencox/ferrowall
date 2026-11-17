import { test } from "node:test";
import assert from "node:assert/strict";
import { csrfToken, headersFor, usesSession } from "../src/api.js";
import { FORMS } from "../src/session.js";

test("an API key call sends basic auth and no CSRF token", () => {
  const headers = headersFor("apikey", { csrf: "t", apiKey: "k:s" });
  assert.equal(headers.authorization, "Basic azpz");
  assert.equal(headers["X-CSRFToken"], undefined);
  assert.equal(usesSession("apikey"), false);
});

test("an anonymous call sends no cookie and no token", () => {
  const headers = headersFor("anonymous", { csrf: "t", apiKey: "k:s" });
  assert.deepEqual(Object.keys(headers), ["content-type"]);
  assert.equal(usesSession("anonymous"), false);
});

test("a session call sends the page's CSRF token", () => {
  assert.equal(headersFor(undefined, { csrf: "t" })["X-CSRFToken"], "t");
  assert.equal(usesSession(undefined), true);
});

test("ferrowall is signed in through its login form, as the stock GUI is", () => {
  assert.deepEqual(FORMS.rust, FORMS.php);
});

test("the CSRF token is read from either GUI's page", () => {
  assert.equal(
    csrfToken('xhr.setRequestHeader("X-CSRFToken", "abc" );'),
    "abc",
  );
  assert.equal(csrfToken('<meta name="csrf-token" content="def">'), "def");
  assert.equal(csrfToken("<p>none</p>"), undefined);
});
