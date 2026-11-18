// Opens one menu page in a signed-in tab and reads its signature.
import { DEFAULT_WAIT_MS, WAIT_MS } from "./masks.js";
import { signature } from "./signature.js";

const LOAD_TIMEOUT_MS = 15000;
const settle = (url) => WAIT_MS[url] ?? DEFAULT_WAIT_MS;

/**
 * Each GUI's page as a fresh document load at its own URL: ferrowall's UI answers the
 * stock GUI's paths itself, so a page and its fragment are opened the same way on both.
 */
async function captureAt(page, base, url, key) {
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

/**
 * @returns {Promise<object|null>} the signature, or null when the page could not be read.
 */
export async function capture(page, side, base, url, key) {
  try {
    const sig = await captureAt(page, base, url, key);
    return { ...sig, side };
  } catch {
    return null;
  }
}
