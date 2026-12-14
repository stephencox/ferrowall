import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { stubFetch, type Sent } from "../test/recorded";
import { SystemUsermanagerPasswordmg } from "./system_usermanager_passwordmg";

const PAGE = "/ferrowall/www/system_usermanager_passwordmg.php";

afterEach(() => vi.unstubAllGlobals());

interface Page {
  pconfig: { language: string | null };
  savemsg: string | null;
  languages: Record<string, string>;
  user_allow_gen_token: boolean;
}

const PAGE_DATA: Page = {
  pconfig: { language: "" },
  savemsg: null,
  languages: { en_US: "English", de_DE: "German" },
  user_allow_gen_token: false,
};

function serve(page: Page, answers: unknown[]) {
  const replies = [...answers];
  return stubFetch(({ url, method }) => {
    if (url === PAGE && method === "GET")
      return new Response(JSON.stringify(page), { status: 200 });
    if (url === PAGE && method === "POST")
      return new Response(JSON.stringify(replies.shift()), { status: 200 });
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[]) =>
  sent
    .filter(({ url, method }) => url === PAGE && method === "POST")
    .map(({ body }) => JSON.parse(body ?? "{}") as Record<string, string>);

test("the page shows the refusals as stock words them", async () => {
  serve(PAGE_DATA, [
    { result: "failed", input_errors: ["The passwords do not match."] },
    {
      result: "failed",
      input_errors: ["Password must have at least 10 characters"],
    },
  ]);
  render(<SystemUsermanagerPasswordmg />);
  await userEvent.type(await screen.findByLabelText("Old password"), "x");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(await screen.findByText("The passwords do not match.")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(
    await screen.findByText("Password must have at least 10 characters"),
  ).toBeVisible();
  expect(screen.queryByText("The passwords do not match.")).toBeNull();
});

test("a forced change shows stock's notice first", async () => {
  serve(
    {
      ...PAGE_DATA,
      savemsg:
        "Your password does not match the selected security policies. Please provide a new one.",
    },
    [],
  );
  render(<SystemUsermanagerPasswordmg />);
  expect(
    await screen.findByText(
      "Your password does not match the selected security policies. Please provide a new one.",
    ),
  ).toBeVisible();
});

test("Save posts the form as the stock page does, then shows its message", async () => {
  const sent = serve(PAGE_DATA, [
    { result: "saved", savemsg: 'Saved settings for user "root"' },
  ]);
  render(<SystemUsermanagerPasswordmg />);
  const language = await screen.findByLabelText("Language");
  expect(
    within(language)
      .getAllByRole("option")
      .map((option) => option.textContent),
  ).toEqual(["System defaults", "English", "German"]);
  await userEvent.type(screen.getByLabelText("Old password"), "old-pw");
  await userEvent.type(screen.getByLabelText("New password"), "new-lab-pw");
  await userEvent.type(screen.getByLabelText("Confirmation"), "new-lab-pw");
  await userEvent.selectOptions(language, "de_DE");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(
    await screen.findByText('Saved settings for user "root"'),
  ).toBeVisible();
  expect(posted(sent)[0]).toEqual({
    passwordfld0: "old-pw",
    passwordfld1: "new-lab-pw",
    passwordfld2: "new-lab-pw",
    language: "de_DE",
    save: "Save",
  });
  // The form is read again: the password fields empty.
  expect(screen.getByLabelText("Old password")).toHaveValue("");
});

test("Request new OTP seed asks first, then shows the code", async () => {
  const sent = serve({ ...PAGE_DATA, user_allow_gen_token: true }, [
    {
      status: "ok",
      otp_seed: "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ",
      otp_seed_url:
        "otpauth://totp/root@labgate?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=OPNsense&image=https://docs.opnsense.org/_static/favicon.png",
    },
  ]);
  render(<SystemUsermanagerPasswordmg />);
  await userEvent.click(
    await screen.findByRole("button", { name: "Request new OTP seed" }),
  );
  const dialog = screen.getByRole("dialog");
  expect(
    within(dialog).getByText(
      "Are you sure you want to request a new OTP token? The previous token will not be valid after this action.",
    ),
  ).toBeVisible();
  await userEvent.click(within(dialog).getByRole("button", { name: "No" }));
  expect(posted(sent)).toEqual([]);
  // The page is hidden from the accessibility tree until the dialog has closed.
  await userEvent.click(
    await screen.findByRole("button", { name: "Request new OTP seed" }),
  );
  await userEvent.click(
    within(screen.getByRole("dialog")).getByRole("button", { name: "Yes" }),
  );
  const code = await screen.findByRole("img", { name: "OTP" });
  expect(code).toBeVisible();
  // As 26.7.11p1 draws it (qrcode.js's createSvgTag(3)): 49 modules and a margin of four,
  // three pixels each.
  expect(code).toHaveAttribute("width", "171");
  expect(code).toHaveAttribute("height", "171");
  expect(posted(sent)).toEqual([{ request_otp_seed: "1" }]);
  expect(
    screen.queryByRole("button", { name: "Request new OTP seed" }),
  ).toBeNull();
});

test("a refused seed request shows a cross", async () => {
  serve({ ...PAGE_DATA, user_allow_gen_token: true }, [{ status: "failed" }]);
  render(<SystemUsermanagerPasswordmg />);
  await userEvent.click(
    await screen.findByRole("button", { name: "Request new OTP seed" }),
  );
  await userEvent.click(
    within(screen.getByRole("dialog")).getByRole("button", { name: "Yes" }),
  );
  expect(await screen.findByTestId("otp-failed")).toBeVisible();
});

test("without the token setting there is no OTP section", async () => {
  serve(PAGE_DATA, []);
  render(<SystemUsermanagerPasswordmg />);
  await screen.findByLabelText("Old password");
  expect(screen.queryByText("OTP")).toBeNull();
});
