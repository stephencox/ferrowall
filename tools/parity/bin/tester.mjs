// The Tester (diag_authentication.php) after a test, through both GUIs, compared by the
// parity tool's rules: for each server type, both from the same config (the throwaway's
// /tmp/cfg.lab: the lab servers of tools/lab and their users), the form filled and "Test"
// pressed. Throwaway VM only; the config is put back from /tmp/cfg.before afterwards.
//   PARITY_CHROME=... node bin/tester.mjs
import { execSync } from "node:child_process";
import { chromium } from "playwright";
import { login } from "../src/session.js";
import { signature } from "../src/signature.js";
import { compare } from "../src/compare.js";
import { createHmac } from "node:crypto";

const bases = { php: "http://127.0.0.1:10540", rust: "http://127.0.0.1:10543" };
const ssh = (command) =>
  execSync(
    "SSHPASS=opnsense sshpass -e ssh -n -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -p 10122 root@127.0.0.1 " +
      JSON.stringify("sh -c '" + command + "'"),
  );
function token() {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
  let bits = "";
  for (const c of "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ")
    bits += alphabet.indexOf(c).toString(2).padStart(5, "0");
  const key = Buffer.from(bits.match(/.{8}/g).map((b) => parseInt(b, 2)));
  const counter = Buffer.alloc(8);
  counter.writeUInt32BE(Math.floor(Date.now() / 1000 / 30), 4);
  const hash = createHmac("sha1", key).update(counter).digest();
  const offset = hash[19] & 15;
  return String((hash.readUInt32BE(offset) & 0x7fffffff) % 1000000).padStart(
    6,
    "0",
  );
}
const cases = [
  ["Local Database", "root", () => "opnsense"],
  ["Lab LDAP", "lisa", () => "lisapass"],
  ["Lab LDAP", "lisa", () => "wrong"],
  ["Lab RADIUS", "rita", () => "ritapass"],
  ["Lab TOTP", "tess", () => token() + "tesspass"],
  ["Lab TOTP", "tess", () => "tesspass"],
];
const browser = await chromium.launch(
  process.env.PARITY_CHROME
    ? { executablePath: process.env.PARITY_CHROME }
    : {},
);
let clean = true;
for (const [server, user, password] of cases) {
  const sigs = {};
  for (const side of ["php", "rust"]) {
    ssh("cp /tmp/cfg.lab /conf/config.xml");
    const context = await browser.newContext({
      viewport: { width: 1440, height: 1000 },
    });
    const page = await context.newPage();
    await login(page, side, bases[side], "root", "opnsense");
    await page.goto(bases[side] + "/diag_authentication.php", {
      waitUntil: "load",
    });
    await page.waitForTimeout(1500);
    if (side === "php") {
      await page.evaluate((value) => {
        document.querySelector("#authmode").value = value;
      }, server);
      await page.fill('input[name="username"]', user);
      await page.fill('input[name="password"]', password());
      await Promise.all([page.waitForLoadState("load"), page.click("#save")]);
    } else {
      await page.getByLabel("Authentication Server").selectOption(server);
      await page.getByLabel("Username").fill(user);
      await page.getByLabel("Password").fill(password());
      await page.getByRole("button", { name: "Test" }).click();
    }
    await page.waitForTimeout(5000);
    sigs[side] = {
      ...(await page.evaluate(signature, { key: "t", mark: 0 })),
      side,
    };
    await context.close();
  }
  const result = compare(sigs.php, sigs.rust, {
    url: "/diag_authentication.php",
    previousRustApi: [],
    liveValues: [],
  });
  console.log(`${server} ${user}: ${result.ok ? "ok" : "DIFF"}`);
  if (!result.ok) {
    clean = false;
    result.reasons
      .slice(0, 10)
      .forEach((reason) => console.log("   " + reason));
  }
}
await browser.close();
ssh("cp /tmp/cfg.before /conf/config.xml");
process.exit(clean ? 0 : 1);
