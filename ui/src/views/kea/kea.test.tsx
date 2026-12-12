import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test } from "vitest";
import { recording } from "../../test/recorded";
import { posted, serveRecorded } from "../../test/serve";
import { KeaCtrlAgent } from "./ctrl_agent";
import { KeaDhcp } from "./dhcp";
import { KeaLeases } from "./leases";

const V4 = "/api/kea/dhcpv4/";
const V6 = "/api/kea/dhcpv6/";

const RECORDED = {
  [`${V4}get`]: "kea_v4_get",
  [`${V4}search_subnet`]: "kea_v4_search_subnet",
  [`${V4}search_reservation`]: "kea_v4_search_reservation",
  [`${V4}search_option`]: "kea_v4_search_option",
  [`${V4}search_peer`]: "kea_v4_search_peer",
  [`${V4}get_reservation`]: "kea_v4_get_reservation",
  [`${V6}get`]: "kea_v6_get",
  [`${V6}search_subnet`]: "kea_v6_search_subnet",
  [`${V6}search_pd_pool`]: "kea_v6_search_pd_pool",
  [`${V6}search_reservation`]: "kea_v6_search_reservation",
  "/api/kea/leases4/search": "kea_leases_v4_search",
  "/api/kea/ctrl_agent/get": "kea_agent_get",
  "/api/kea/service/status": "kea_service_status",
};

afterEach(() => {
  window.location.hash = "";
});

test("v4's reservations export as CSV and import through upload_reservations", async () => {
  window.location.hash = "#reservations";
  const sent = serveRecorded(RECORDED, {
    [`${V4}upload_reservations`]: () =>
      '{"validations":[{"sequence":0,"message":"A value is required.","field":"subnet"}],"inserted":0,"updated":0,"uuids":[]}',
  });
  render(<KeaDhcp family="v4" />);
  expect(await screen.findByText("01:02:00:00:00:00:11")).toBeVisible();
  expect(screen.getByRole("link", { name: "Export as csv" })).toHaveAttribute(
    "href",
    `${V4}download_reservations`,
  );
  await userEvent.click(screen.getByRole("button", { name: "Import csv" }));
  const upload = await screen.findByRole("dialog", {
    name: "Import Reservations",
  });
  const file = new File(
    ["hw_address,ip_address\n02:00:00:00:02:99,10.9.9.9\n"],
    "r.csv",
    {
      type: "text/csv",
    },
  );
  await userEvent.upload(within(upload).getByLabelText("File"), file);
  await userEvent.click(within(upload).getByRole("button", { name: "Import" }));
  expect(
    await within(upload).findByText("1: subnet: A value is required."),
  ).toBeVisible();
  expect(
    JSON.parse(posted(sent, `${V4}upload_reservations`)[0]?.body ?? "{}"),
  ).toEqual({ payload: "hw_address,ip_address\n02:00:00:00:02:99,10.9.9.9\n" });
});

test("v6 has a PD Pools tab and v4 doesn't", async () => {
  serveRecorded(RECORDED);
  const { unmount } = render(<KeaDhcp family="v6" />);
  expect(await screen.findByRole("tab", { name: "PD Pools" })).toBeVisible();
  unmount();
  render(<KeaDhcp family="v4" />);
  expect(await screen.findByRole("tab", { name: "HA Peers" })).toBeVisible();
  expect(screen.queryByRole("tab", { name: "PD Pools" })).toBeNull();
});

test("a lease's Add Reservation by MAC opens #reservations with its subnet, MAC and address", async () => {
  serveRecorded(RECORDED);
  const { unmount } = render(<KeaLeases family="v4" />);
  const row = (await screen.findByText("192.0.2.100")).closest("tr");
  if (!row) throw new Error("no lease row");
  // 26.7.11: one button per identifier the lease has; this lease has only a MAC.
  expect(
    within(row).queryByRole("link", { name: "Add Reservation by Client ID" }),
  ).toBeNull();
  const add = within(row).getByRole("link", {
    name: "Add Reservation by MAC Address",
  });
  const target = new URL(add.getAttribute("href") ?? "", "http://lab");
  expect(target.pathname).toBe("/ui/kea/dhcp/v4");
  expect(target.hash.split("?")[0]).toBe("#reservations");
  const params = new URLSearchParams(target.hash.split("?")[1]);
  expect([...params.keys()]).toEqual([
    "subnet_uuid",
    "ip_address",
    "hostname",
    "hw_address",
  ]);
  expect(params.get("subnet_uuid")).toMatch(/^[0-9a-f-]{36}$/);
  expect(params.get("ip_address")).toBe("192.0.2.100");
  expect(params.get("hw_address")).toBe("02:00:00:00:01:00");
  // The reserved lease offers Find Reservation, searching its MAC.
  const reserved = screen.getByText("192.0.2.10").closest("tr");
  if (!reserved) throw new Error("no reserved row");
  expect(
    within(reserved).getByRole("link", { name: "Find Reservation" }),
  ).toHaveAttribute(
    "href",
    "/ui/kea/dhcp/v4#reservations&search=02%3A00%3A00%3A00%3A00%3A10",
  );
  unmount();
  // The lease's subnet as one the reservation dialog offers.
  const subnet = "11111111-1111-4111-8111-111111111111";
  params.set("subnet_uuid", subnet);
  window.location.hash = `#reservations?${params.toString()}`;
  // Another subnet listed first: without the preselect, the dialog would show that one.
  const reservation = JSON.parse(recording("kea_v4_get_reservation").body) as {
    reservation: { subnet: Record<string, unknown> };
  };
  const [option] = Object.values(reservation.reservation.subnet);
  reservation.reservation.subnet = {
    "22222222-2222-4222-8222-222222222222": {
      value: "198.51.100.0/24",
      selected: 0,
    },
    [subnet]: option,
  };
  serveRecorded(RECORDED, {
    [`${V4}get_reservation`]: () => JSON.stringify(reservation),
  });
  render(<KeaDhcp family="v4" />);
  const dialog = await screen.findByRole("dialog", {
    name: "Edit Reservation",
  });
  // The dialog opens at once and fills its fields when the reservation arrives.
  expect(await within(dialog).findByDisplayValue("192.0.2.100")).toBeVisible();
  expect(within(dialog).getByDisplayValue("02:00:00:00:01:00")).toBeVisible();
  // dhcpv4.volt (26.7.11): the lease's subnet preselected.
  expect(within(dialog).getByRole("combobox", { name: "Subnet" })).toHaveValue(
    subnet,
  );
});

test("a lease with a client ID offers a reservation by each identifier", async () => {
  const answer = JSON.parse(recording("kea_leases_v4_search").body) as {
    rows: Record<string, unknown>[];
  };
  for (const row of answer.rows)
    if (row.address === "192.0.2.100") row.client_id = "01:02:03:04";
  serveRecorded(RECORDED, {
    "/api/kea/leases4/search": () => JSON.stringify(answer),
  });
  render(<KeaLeases family="v4" />);
  const row = (await screen.findByText("192.0.2.100")).closest("tr");
  if (!row) throw new Error("no lease row");
  const hash = (name: string) =>
    new URLSearchParams(
      (
        within(row).getByRole("link", { name }).getAttribute("href") ?? ""
      ).split("?")[1],
    );
  const byMac = hash("Add Reservation by MAC Address");
  expect(byMac.get("hw_address")).toBe("02:00:00:00:01:00");
  expect(byMac.has("client_id")).toBe(false);
  const byClient = hash("Add Reservation by Client ID");
  expect(byClient.get("client_id")).toBe("01:02:03:04");
  expect(byClient.has("hw_address")).toBe(false);
});

test("a v6 lease offers a reservation by its DUID, with its subnet and address", async () => {
  serveRecorded({
    ...RECORDED,
    "/api/kea/leases6/search": "kea_leases_v6_search",
  });
  render(<KeaLeases family="v6" />);
  const row = (await screen.findByText("2001:db8:1::150")).closest("tr");
  if (!row) throw new Error("no lease row");
  // No MAC on this lease: only the DUID's button.
  expect(
    within(row).queryByRole("link", { name: "Add Reservation by MAC Address" }),
  ).toBeNull();
  const href =
    within(row)
      .getByRole("link", { name: "Add Reservation by DUID" })
      .getAttribute("href") ?? "";
  expect(href.split("?")[0]).toBe("/ui/kea/dhcp/v6#reservations");
  const params = new URLSearchParams(href.split("?")[1]);
  expect([...params.keys()]).toEqual([
    "subnet_uuid",
    "ip_address",
    "prefix",
    "hostname",
    "duid",
  ]);
  expect(params.get("ip_address")).toBe("2001:db8:1::150");
  expect(params.get("duid")).toBe("00:01:00:01:aa:bb:cc:dd:02:00:00:00:01:50");
});

test("Delete Lease posts del_lease with the address and shows a refusal", async () => {
  const sent = serveRecorded(RECORDED, {
    "/api/kea/leases4/del_lease/192.0.2.100": () =>
      new Response(
        '{"errorMessage":"Failed to delete lease(s): 192.0.2.100: busy","errorTitle":"","errorLevel":"error"}',
        { status: 500 },
      ),
  });
  render(<KeaLeases family="v4" />);
  const row = (await screen.findByText("192.0.2.100")).closest("tr");
  if (!row) throw new Error("no lease row");
  await userEvent.click(
    within(row).getByRole("button", { name: "Delete Lease" }),
  );
  const confirm = await screen.findByRole("dialog");
  await userEvent.click(within(confirm).getByRole("button", { name: "Yes" }));
  await waitFor(() =>
    expect(posted(sent, "/api/kea/leases4/del_lease/192.0.2.100")).toHaveLength(
      1,
    ),
  );
  expect(
    await screen.findByText(
      /Failed to delete lease\(s\): 192\.0\.2\.100: busy/,
    ),
  ).toBeVisible();
});

test("the agent page's Apply saves the form, then posts kea/service/reconfigure", async () => {
  const sent = serveRecorded(RECORDED, {
    "/api/kea/ctrl_agent/set": () => '{"result":"saved"}',
    "/api/kea/service/reconfigure": () => '{"status":"ok"}',
  });
  render(<KeaCtrlAgent />);
  expect(await screen.findByDisplayValue("8000")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, "/api/kea/service/reconfigure")).toHaveLength(1),
  );
  const saves = posted(sent, "/api/kea/ctrl_agent/set");
  expect(saves).toHaveLength(1);
  expect(sent.indexOf(saves[0] as (typeof sent)[number])).toBeLessThan(
    sent.indexOf(
      posted(sent, "/api/kea/service/reconfigure")[0] as (typeof sent)[number],
    ),
  );
});
