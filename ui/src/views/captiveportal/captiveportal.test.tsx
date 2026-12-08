import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { posted, serveRecorded } from "../../test/serve";
import { CaptivePortal } from "./index";
import { CaptivePortalSessions } from "./sessions";
import { CaptivePortalVouchers } from "./vouchers";

const S = "/api/captiveportal/settings/";
const T = "/api/captiveportal/template/";
const X = "/api/captiveportal/session/";
const V = "/api/captiveportal/voucher/";

const RECORDED = {
  [`${S}search_zones`]: "portal_zone_search",
  [`${T}search_templates`]: "portal_template_search",
  "/api/captiveportal/service/status": "portal_service_status",
  [`${X}search`]: "portal_session_search",
  [`${X}zones`]: "portal_session_zones",
  [`${V}list_providers`]: "portal_voucher_providers",
  [`${V}list_voucher_groups/labvouchers`]: "portal_voucher_groups",
  [`${V}list_vouchers/labvouchers/labgroup`]: "portal_voucher_list",
};

const body = (request: { body?: string } | undefined) =>
  JSON.parse(request?.body ?? "{}") as Record<string, unknown>;

let opened: string[] = [];
let saved: Blob[] = [];

beforeEach(() => {
  opened = [];
  saved = [];
  vi.spyOn(window, "open").mockImplementation((url) => {
    opened.push(String(url));
    return null;
  });
  vi.stubGlobal(
    "URL",
    Object.assign(URL, {
      createObjectURL: (blob: Blob) => {
        saved.push(blob);
        return "blob:x";
      },
      revokeObjectURL: () => undefined,
    }),
  );
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(
    () => undefined,
  );
});

afterEach(() => {
  vi.restoreAllMocks();
  window.location.hash = "";
});

test("the zone's allowed origins show only in advanced mode with Specific origins", async () => {
  serveRecorded(RECORDED, {
    [`${S}get_zone/*`]: () => recording("portal_zone_get").body,
  });
  render(<CaptivePortal />);
  const row = (await screen.findByText("lab zone")).closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(within(row).getByRole("button", { name: "Edit" }));
  const dialog = await screen.findByRole("dialog");
  await within(dialog).findByLabelText("Description");
  expect(within(dialog).queryByLabelText("Allowed origins")).toBeNull();
  await userEvent.click(
    within(dialog).getByRole("checkbox", { name: "advanced mode" }),
  );
  expect(await within(dialog).findByLabelText("Allowed origins")).toBeTruthy();
  await userEvent.selectOptions(
    within(dialog).getByLabelText("Cross-origin access"),
    "same_origin",
  );
  await waitFor(() =>
    expect(within(dialog).queryByLabelText("Allowed origins")).toBeNull(),
  );
});

test("a template's upload posts the file as base64 content", async () => {
  window.location.hash = "#template";
  const sent = serveRecorded(RECORDED, {
    [`${T}save_template`]: () => '{"name":"uploaded"}',
  });
  render(<CaptivePortal />);
  expect(await screen.findByText("labtemplate")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Add template" }));
  const dialog = await screen.findByRole("dialog");
  await userEvent.type(
    within(dialog).getByLabelText("Template name"),
    "uploaded",
  );
  const file = new File(
    [new Uint8Array([0x50, 0x4b, 0x03, 0x04, 0xff])],
    "t.zip",
  );
  await userEvent.upload(within(dialog).getByLabelText("File input"), file);
  await userEvent.click(within(dialog).getByRole("button", { name: "Upload" }));
  await waitFor(() =>
    expect(posted(sent, `${T}save_template`)).toHaveLength(1),
  );
  expect(body(posted(sent, `${T}save_template`)[0])).toEqual({
    name: "uploaded",
    content: btoa("\x50\x4b\x03\x04\xff"),
  });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

test("a template's edit keeps its uuid, a failed upload shows the error", async () => {
  window.location.hash = "#template";
  const sent = serveRecorded(RECORDED, {
    [`${T}save_template`]: () => '{"name":"labtemplate","error":"Not a zip"}',
  });
  render(<CaptivePortal />);
  const row = (await screen.findByText("labtemplate")).closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(within(row).getByRole("button", { name: "Download" }));
  expect(opened[0]).toBe(`${T}get_template/6b13bfdf61d04/`);
  await userEvent.click(within(row).getByRole("button", { name: "Edit" }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByLabelText("Template name")).toHaveValue(
    "labtemplate",
  );
  await userEvent.click(within(dialog).getByRole("button", { name: "Upload" }));
  expect(await screen.findByText("Not a zip")).toBeVisible();
  const posts = posted(sent, `${T}save_template`);
  expect(body(posts[0]).name).toBe("labtemplate");
  expect(typeof body(posts[0]).uuid).toBe("string");
});

test("the zone filter posts selected_zones, Disconnect posts the session", async () => {
  const sent = serveRecorded(RECORDED, {
    [`${X}disconnect`]: () => '{"terminateCause":"ADMIN-RESET"}',
  });
  render(<CaptivePortalSessions />);
  expect(await screen.findByText("labuser")).toBeVisible();
  const zones = await screen.findByRole("listbox", { name: "All Zones" });
  await waitFor(() =>
    expect(
      within(zones).getByRole("option", { name: "lab zone" }),
    ).toBeTruthy(),
  );
  await userEvent.selectOptions(zones, ["0"]);
  await waitFor(() =>
    expect(
      posted(sent, `${X}search`).some(
        (request) => JSON.stringify(body(request).selected_zones) === '["0"]',
      ),
    ).toBe(true),
  );
  const row = screen.getByText("labuser").closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(
    within(row).getByRole("button", { name: "Disconnect" }),
  );
  await userEvent.click(await screen.findByRole("button", { name: "Yes" }));
  await waitFor(() => expect(posted(sent, `${X}disconnect`)).toHaveLength(1));
  const session = (
    JSON.parse(recording("portal_session_search").body) as {
      rows: { userName: string; sessionId: string }[];
    }
  ).rows.find((found) => found.userName === "labuser");
  expect(body(posted(sent, `${X}disconnect`)[0])).toEqual({
    sessionId: session?.sessionId,
  });
});

test("Create vouchers downloads the generated vouchers as CSV", async () => {
  const sent = serveRecorded(RECORDED, {
    [`${V}generate_vouchers/labvouchers`]: () =>
      JSON.stringify([
        {
          username: 'a"b',
          password: "pw1",
          vouchergroup: "lab",
          validity: 14400,
          expirytime: 0,
          starttime: null,
        },
      ]),
  });
  render(<CaptivePortalVouchers />);
  expect(await screen.findByText(":fqvLP#y")).toBeVisible();
  await userEvent.click(
    screen.getByRole("button", { name: "Create vouchers" }),
  );
  const dialog = await screen.findByRole("dialog");
  const group = within(dialog).getByLabelText("Groupname");
  await userEvent.clear(group);
  await userEvent.type(group, "Lab");
  await userEvent.click(
    within(dialog).getByRole("button", { name: "Generate" }),
  );
  await waitFor(() => expect(saved).toHaveLength(1));
  expect(body(posted(sent, `${V}generate_vouchers/labvouchers`)[0])).toEqual({
    count: "1",
    validity: "14400",
    expirytime: "0",
    vouchergroup: "Lab",
  });
  expect(await saved[0]?.text()).toBe(
    'username,password,vouchergroup,expirytime,validity\n"a"b","pw1","lab","0","14400"\n',
  );
});

test("Expire selected vouchers posts each selected voucher", async () => {
  const sent = serveRecorded(RECORDED, {
    [`${V}expire_voucher/labvouchers`]: () => '{"status":"ok"}',
  });
  render(<CaptivePortalVouchers />);
  const row = (await screen.findByText(":fqvLP#y")).closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(within(row).getByRole("checkbox"));
  await userEvent.click(
    screen.getByRole("button", { name: "Expire selected vouchers" }),
  );
  await userEvent.click(await screen.findByRole("button", { name: "Yes" }));
  await waitFor(() =>
    expect(posted(sent, `${V}expire_voucher/labvouchers`)).toHaveLength(1),
  );
  expect(body(posted(sent, `${V}expire_voucher/labvouchers`)[0])).toEqual({
    username: ":fqvLP#y",
  });
});

test("without a voucher server the page says to set one up", async () => {
  serveRecorded({ [`${V}list_providers`]: "portal_none_voucher_providers" });
  render(<CaptivePortalVouchers />);
  expect(
    await screen.findByText(/Please setup a voucher server first/),
  ).toBeVisible();
  // Stock's alert is over the page, still drawn: its empty selects say "Nothing selected"
  // (found by the release rehearsal's golden state, where the page was the alert alone).
  expect(screen.getByRole("button", { name: "Create vouchers" })).toBeVisible();
  expect(screen.getAllByText("Nothing selected")).toHaveLength(2);
});
