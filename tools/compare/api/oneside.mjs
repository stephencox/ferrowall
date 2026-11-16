// Same API calls against stock PHP (session + CSRF) and the Rust port (bearer); raw bodies to out/{php,rust}/<n>.json.
// PLAYWRIGHT can point at a playwright index.mjs outside node_modules.
const { chromium } = await import(process.env.PLAYWRIGHT ?? "playwright");
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
const [out, callsFile, side] = process.argv.slice(2);
const calls = JSON.parse(readFileSync(callsFile, "utf8"));
mkdirSync(`${out}/php`, { recursive: true });
mkdirSync(`${out}/rust`, { recursive: true });
const browser = await chromium.launch({ executablePath: "/usr/bin/google-chrome-stable" });
const page = await browser.newPage();
const php = "http://127.0.0.1:10440";
await page.goto(php + "/");
await page.fill("#usernamefld", "root");
await page.fill("#passwordfld", "opnsense");
await page.click('button[name="login"]');
await page.waitForLoadState("networkidle");
await page.goto(php + "/ui/core/license");
await page.waitForTimeout(1500);
const csrf = ((await page.content()).match(/X-CSRFToken", "([^"]+)"/) ?? [])[1] ?? "";
const rust = "http://127.0.0.1:10443";
const login = await (await fetch(rust + "/api/core/auth/login", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ username: "root", password: "opnsense" }) })).json();
for (const [index, call] of calls.entries()) {
  const [method, path, body] = call;
  const data = method === "POST" ? JSON.stringify(body ?? {}) : undefined;
  if (side === "php") {
    const p = await page.request.fetch(php + path, { method, headers: { "X-CSRFToken": csrf, "content-type": "application/json" }, data });
    writeFileSync(`${out}/php/${index}.json`, await p.text());
    console.log(index, method, path, p.status());
  } else {
    const r = await fetch(rust + path, { method, headers: { authorization: `Bearer ${login.token}`, "content-type": "application/json" }, body: data });
    writeFileSync(`${out}/rust/${index}.json`, await r.text());
    console.log(index, method, path, r.status);
  }
}
await browser.close();
