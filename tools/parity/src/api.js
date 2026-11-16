// Sends the same API call to the stock GUI (as a signed-in browser session, with its CSRF
// token) and to ferrowall (with a bearer token), and returns both raw answers.
import { execFileSync } from "node:child_process";
import { login } from "./session.js";

/** A signed-in client for one side. `call(method, path, body)` resolves to `{ status, text }`. */
export async function connect(side, base, user, pass, browser) {
  if (side === "php") {
    const page = await (await browser.newContext()).newPage();
    await login(page, "php", base, user, pass);
    // Any MVC page carries the session's CSRF token in its script setup.
    await page.goto(base + "/ui/core/license");
    const csrf = (await page.content()).match(/X-CSRFToken", "([^"]+)"/)?.[1];
    if (!csrf) throw new Error("php: no CSRF token on /ui/core/license");
    return async (method, path, body) => {
      const response = await page.request.fetch(base + path, {
        method,
        headers: { "X-CSRFToken": csrf, "content-type": "application/json" },
        data: method === "POST" ? JSON.stringify(body ?? {}) : undefined,
      });
      return { status: response.status(), text: await response.text() };
    };
  }
  const answer = await fetch(base + "/api/core/auth/login", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ username: user, password: pass }),
  });
  const { token } = await answer.json();
  if (!token) throw new Error("rust: login gave no token");
  return async (method, path, body) => {
    const response = await fetch(base + path, {
      method,
      headers: {
        authorization: `Bearer ${token}`,
        "content-type": "application/json",
      },
      body: method === "POST" ? JSON.stringify(body ?? {}) : undefined,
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
