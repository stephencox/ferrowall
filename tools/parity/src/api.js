// Sends the same API call to the stock GUI and to ferrowall, each signed in through its login
// form with the session's CSRF token (or as an anonymous or API key client), and returns both
// raw answers.
import { execFileSync } from "node:child_process";
import { contextOptions } from "./context.js";
import { login } from "./session.js";

/** The session's CSRF token on a page: the stock layout's script setup, or ferrowall's meta tag. */
export const csrfToken = (html) =>
  html.match(/X-CSRFToken", "([^"]+)"/)?.[1] ??
  html.match(/<meta name="csrf-token" content="([^"]+)"/)?.[1];

/** Whether a call goes with the signed-in browser session (the default) or on its own. */
export const usesSession = (client) =>
  client !== "anonymous" && client !== "apikey";

/** The headers of a call: a session's CSRF token, an API key as basic auth, or neither. */
export function headersFor(client, { csrf, apiKey }) {
  const headers = { "content-type": "application/json" };
  if (client === "apikey")
    headers.authorization = `Basic ${Buffer.from(apiKey).toString("base64")}`;
  else if (usesSession(client)) headers["X-CSRFToken"] = csrf;
  return headers;
}

/**
 * A client for one side, signed in through the side's login form as a person would, so both
 * GUIs are asked as the same kind of client (a browser session with its CSRF token).
 * `call(method, path, body, options)` resolves to `{ status, text }`; `options.client` may be
 * "anonymous" (no session) or "apikey" (the `key:secret` in `apiKey`).
 */
export async function connect(side, base, user, pass, browser, apiKey) {
  const page = await (await browser.newContext(contextOptions())).newPage();
  await login(page, side, base, user, pass);
  // Any MVC page carries the session's CSRF token.
  await page.goto(`${base}/ui/core/license`);
  const csrf = csrfToken(await page.content());
  if (!csrf) throw new Error(`${side}: no CSRF token on /ui/core/license`);
  return async (method, path, body, options = {}) => {
    if (options.client === "apikey" && !apiKey)
      throw new Error(`${method} ${path} needs --api-key-file`);
    const headers = headersFor(options.client, { csrf, apiKey });
    const data = method === "GET" ? undefined : JSON.stringify(body ?? {});
    if (usesSession(options.client)) {
      const response = await page.request.fetch(base + path, {
        method,
        headers,
        data,
      });
      return { status: response.status(), text: await response.text() };
    }
    const response = await fetch(base + path, {
      method,
      headers,
      body: data,
      redirect: "manual",
    });
    return { status: response.status, text: await response.text() };
  };
}

/** True when a set has a POST other than a search, which may save to config.xml. */
export const mayWrite = (calls) =>
  calls.some(([method, path]) => method === "POST" && !/\/search/.test(path));

/** The guest's /conf/config.xml over SSH (password login, as on the test VM). */
export function fetchConfig({ host, port, user, pass }) {
  return execFileSync(
    "sshpass",
    [
      "-e",
      "ssh",
      "-o",
      "StrictHostKeyChecking=no",
      "-o",
      "UserKnownHostsFile=/dev/null",
      "-o",
      "PreferredAuthentications=password",
      "-o",
      "PubkeyAuthentication=no",
      "-o",
      "LogLevel=ERROR",
      "-p",
      String(port),
      `${user}@${host}`,
      "cat /conf/config.xml",
    ],
    {
      env: { ...process.env, SSHPASS: pass },
      encoding: "utf8",
      maxBuffer: 64 * 1024 * 1024,
    },
  );
}

/** config.xml without what every save changes: the revision block and persisted_at stamps. */
export const comparableConfig = (xml) =>
  xml
    .replace(/<revision>[\s\S]*?<\/revision>/g, "")
    .replace(/ persisted_at="[^"]*"/g, "");
