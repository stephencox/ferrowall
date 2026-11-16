// Opens one menu page in a signed-in tab and reads its signature.
import { DEFAULT_WAIT_MS, WAIT_MS } from "./masks.js";
import { signature } from "./signature.js";

const LOAD_TIMEOUT_MS = 15000;
const settle = (url) => WAIT_MS[url] ?? DEFAULT_WAIT_MS;

/** The stock GUI: each page is a fresh document load. */
async function capturePhp(page, base, url, key) {
  await page.goto("about:blank");
  try {
    await page.goto(base + url, {
      waitUntil: "load",
      timeout: LOAD_TIMEOUT_MS,
    });
  } catch (error) {
    // A page whose load event never fires is still read, as a person would see it.
    if (!/Timeout/.test(error.message)) throw error;
  }
  await page.waitForTimeout(settle(url));
  return page.evaluate(signature, { key, mark: 0 });
}

/** ferrowall: a single-page app, so pages change by hash, the way its own links do. */
async function captureRust(page, base, url, key) {
  const hash = "#" + url.replace(/#/g, "!");
  // A legacy link (firewall_rule_lookup.php) is a real document load away from "/"; the app
  // only routes hashes on its own document.
  if (new URL(page.url()).pathname !== "/")
    await page.goto(base + "/#/__blank", { waitUntil: "load" });
  const samePath = await page.evaluate(
    (target) => location.hash.split("!")[0] === target.split("!")[0],
    hash,
  );
  if (samePath) {
    // Opening a tab of the page already shown would not reload it.
    await page.evaluate(() => (location.hash = "#/__blank"));
    await page.waitForTimeout(400);
  }
  const start = await page.evaluate((target) => {
    performance.clearResourceTimings();
    const mark = performance.now();
    location.hash = target;
    return { mark, origin: performance.timeOrigin };
  }, hash);
  await page.waitForTimeout(settle(url));
  // A route that is a real document load (the legacy lookup links) starts a new clock.
  const sameDocument =
    (await page.evaluate(() => performance.timeOrigin)) === start.origin;
  return page.evaluate(signature, { key, mark: sameDocument ? start.mark : 0 });
}

/**
 * @returns {Promise<object|null>} the signature, or null when the page could not be read.
 */
export async function capture(page, side, base, url, key) {
  try {
    const sig =
      side === "php"
        ? await capturePhp(page, base, url, key)
        : await captureRust(page, base, url, key);
    return { ...sig, side };
  } catch {
    return null;
  }
}
