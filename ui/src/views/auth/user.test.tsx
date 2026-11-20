import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { AuthUser } from "./user";

const API = "/api/auth/user/";
const ok = (body: unknown) =>
  new Response(JSON.stringify(body), { status: 200 });

/** The stock GUI's answers, as recorded, for the calls the page makes. */
function serve() {
  return stubFetch(({ url, method }) => {
    if (url === "/ferrowall/forms/OPNsense/Auth/dialogUser")
      return ok(recordedForm("OPNsense/Auth/dialogUser"));
    if (url === "/ferrowall/forms/OPNsense/Auth/dialogUser/grid/dialogUser")
      return ok(recordedForm("OPNsense/Auth/dialogUser", "grid"));
    if (url === `${API}search/`)
      return new Response(recording("auth_user_search_after").body);
    if (url.startsWith(`${API}get/`) && url.length > `${API}get/`.length)
      return new Response(recording("auth_user_get").body);
    if (url === `${API}search_api_key/`)
      return ok({
        total: 1,
        rowCount: 1,
        current: 1,
        rows: [{ username: "root", key: "KEYROOT", id: "S0VZUk9PVA==" }],
      });
    if (url.startsWith(`${API}del_api_key/`)) return ok({ result: "deleted" });
    if (url === `${API}new_otp_seed`)
      return ok({
        seed: "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP",
        otp_uri_template:
          "otpauth://totp/|USER|@labgate.internal?secret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP&amp;issuer=OPNsense",
      });
    if (url === `${API}upload` && method === "POST")
      return ok({
        validations: [],
        inserted: 1,
        updated: 0,
        uuids: [],
        fieldnames: ["name"],
      });
    return new Response("", { status: 404 });
  });
}

const posts = (sent: Sent[]) => sent.filter(({ method }) => method === "POST");

test("the users page lists, edits and keeps the OTP seed hidden until asked", async () => {
  serve();
  render(<AuthUser />);
  expect(await screen.findByText("alice")).toBeVisible();
  expect(screen.getByText("limited")).toBeVisible();
  // The edit dialog: the OTP seed shows only after "show", with a new one on request.
  const row = screen.getByText("alice").closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(within(row).getByRole("button", { name: "Edit" }));
  const show = await screen.findByRole("button", { name: "show" });
  expect(screen.queryByRole("img", { name: "OTP QR code" })).toBeNull();
  await userEvent.click(show);
  await userEvent.click(screen.getByRole("button", { name: "new" }));
  expect(await screen.findByRole("img", { name: "OTP QR code" })).toBeVisible();
  expect(
    screen.getByDisplayValue("JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP"),
  ).toBeVisible();
});

test("the api keys tab lists and deletes a key", async () => {
  const sent = serve();
  render(<AuthUser />);
  await userEvent.click(await screen.findByRole("tab", { name: "ApiKeys" }));
  expect(await screen.findByText("KEYROOT")).toBeVisible();
  const row = screen.getByText("KEYROOT").closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(within(row).getByRole("button", { name: "Delete" }));
  await userEvent.click(
    within(await screen.findByRole("dialog")).getByRole("button", {
      name: "Delete",
    }),
  );
  await waitFor(() =>
    expect(posts(sent).map(({ url }) => url)).toContain(
      `${API}del_api_key/S0VZUk9PVA==`,
    ),
  );
});

test("users import from a csv file", async () => {
  const sent = serve();
  render(<AuthUser />);
  await screen.findByText("alice");
  await userEvent.click(screen.getByRole("button", { name: "Import csv" }));
  const file = new File(["name;descr\ncarol;Carol\n"], "users.csv", {
    type: "text/csv",
  });
  await userEvent.upload(await screen.findByLabelText("File"), file);
  await userEvent.click(screen.getByRole("button", { name: "Import" }));
  await waitFor(() => {
    const upload = posts(sent).find(({ url }) => url === `${API}upload`);
    expect(JSON.parse(upload?.body ?? "{}")).toEqual({
      payload: "name;descr\ncarol;Carol\n",
    });
  });
});
