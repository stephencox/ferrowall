// Signs in to either GUI through its own login form, as a person would.

const FORMS = {
  php: {
    user: "#usernamefld",
    pass: "#passwordfld",
    submit: 'button[name="login"]',
  },
  rust: {
    user: 'input[name="username"]',
    pass: 'input[name="password"]',
    submit: 'button[type="submit"]',
  },
};

/**
 * @param {import("playwright").Page} page
 * @param {"php"|"rust"} side
 * @param {string} base for example http://127.0.0.1:10440
 */
export async function login(page, side, base, user, pass) {
  const form = FORMS[side];
  await page.goto(base + "/", { waitUntil: "load" });
  await page.fill(form.user, user);
  await page.fill(form.pass, pass);
  await Promise.all([
    page.waitForLoadState("networkidle"),
    page.click(form.submit),
  ]);
  await page.waitForTimeout(1000);
  if (await page.locator(form.pass).count()) {
    throw new Error(
      `${side}: still on the login form after signing in as ${user}`,
    );
  }
}
