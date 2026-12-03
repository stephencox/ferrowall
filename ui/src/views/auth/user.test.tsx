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
const KEYS = "/api/auth/user_api_key/";
const ok = (body: unknown) =>
  new Response(JSON.stringify(body), { status: 200 });

/** The stock GUI's answers, as recorded, for the calls the page makes. */
function serve() {
  return stubFetch(({ url, method }) => {
    if (url === "/ferrowall/forms/OPNsense/Auth/dialogUser")
      return ok(recordedForm("OPNsense/Auth/dialogUser"));
    if (url === "/ferrowall/forms/OPNsense/Auth/dialogUser/grid/dialogUser")
      return ok(recordedForm("OPNsense/Auth/dialogUser", "grid"));
    if (url === `${API}search/`) {
      // alice past her expiry date, and held by two authorities.
      const found = JSON.parse(recording("auth_user_search_after").body) as {
        rows: Record<string, unknown>[];
      };
      for (const row of found.rows)
        if (row.name === "alice")
          Object.assign(row, {
            expires: "01/31/2020",
            authority_fmt: "[*] unrestricted,[2] limited",
          });
      return ok(found);
    }
    if (url.startsWith(`${API}get/`) && url.length > `${API}get/`.length)
      return new Response(recording("auth_user_get").body);
    if (url === "/ferrowall/forms/OPNsense/Auth/dialogApiKey")
      return ok(recordedForm("OPNsense/Auth/dialogApiKey"));
    if (url === `${KEYS}search/`)
      return ok({
        total: 1,
        rowCount: 1,
        current: 1,
        rows: [
          {
            uuid: "S0VZUk9PVA==",
            username: "root",
            key: "KEYROOT",
            created: String(new Date(2026, 11, 3, 8, 32).getTime() / 1000),
            descr: "lab key",
          },
        ],
      });
    if (url === `${KEYS}get/S0VZUk9PVA==`)
      return ok({
        apikey: {
          username: "root",
          key: "KEYROOT",
          created: "",
          descr: "lab key",
        },
      });
    if (url.startsWith(`${KEYS}set/`)) return ok({ result: "saved" });
    if (url.startsWith(`${KEYS}del/`)) return ok({ result: "deleted" });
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

test("the api keys tab lists, describes and deletes a key", async () => {
  const sent = serve();
  render(<AuthUser />);
  await userEvent.click(await screen.findByRole("tab", { name: "ApiKeys" }));
  expect(await screen.findByText("KEYROOT")).toBeVisible();
  const row = () => {
    const found = screen.getByText("KEYROOT").closest("tr");
    if (!found) throw new Error("no row");
    return found;
  };
  expect(row()).toHaveTextContent("Dec 3, 2026 8:32 AM");
  expect(row()).toHaveTextContent("lab key");
  await userEvent.click(within(row()).getByRole("button", { name: "Edit" }));
  const dialog = await screen.findByRole("dialog", { name: "API key" });
  const descr = within(dialog).getByLabelText("Description");
  await userEvent.clear(descr);
  await userEvent.type(descr, "renamed");
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => {
    const set = posts(sent).find(
      ({ url }) => url === `${KEYS}set/S0VZUk9PVA==`,
    );
    expect(JSON.parse(set?.body ?? "{}")).toMatchObject({
      apikey: { descr: "renamed" },
    });
  });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await userEvent.click(within(row()).getByRole("button", { name: "Delete" }));
  await userEvent.click(
    within(await screen.findByRole("dialog")).getByRole("button", {
      name: "Delete",
    }),
  );
  await waitFor(() =>
    expect(posts(sent).map(({ url }) => url)).toContain(
      `${KEYS}del/S0VZUk9PVA==`,
    ),
  );
});

test("an expired user is shown as disabled, each authority on its own line", async () => {
  serve();
  render(<AuthUser />);
  const alice = (await screen.findByText("alice")).closest("tr");
  const root = screen
    .getAllByText("root")
    .map((cell) => cell.closest("tr"))
    .find((found) => found?.querySelector("[data-user-state]"));
  if (!alice || !root) throw new Error("no rows");
  expect(alice.querySelector("[data-user-state]")).toHaveAttribute(
    "data-user-state",
    "disabled",
  );
  expect(root.querySelector("[data-user-state]")).toHaveAttribute(
    "data-user-state",
    "admin",
  );
  const lines = [...alice.querySelectorAll("span")].find((span) =>
    span.querySelector("br"),
  );
  expect(lines?.querySelectorAll("br")).toHaveLength(1);
  expect(lines).toHaveTextContent("[*] unrestricted[2] limited");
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
