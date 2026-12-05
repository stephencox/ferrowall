import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test } from "vitest";
import { posted, serveRecorded } from "../../test/serve";
import { DnsmasqLeases } from "./leases";
import { DnsmasqSettings } from "./settings";

const API = "/api/dnsmasq/settings/";
// The recorded tag list's uuids are masked, made distinct again when served.
const UUID =
  /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

const RECORDED = {
  [`${API}get`]: "dnsmasq_settings_get",
  [`${API}search_host`]: "dnsmasq_settings_search_host",
  [`${API}search_range`]: "dnsmasq_settings_search_range",
  [`${API}get_tag_list`]: "dnsmasq_settings_get_tag_list",
  [`${API}get_range`]: "dnsmasq_settings_get_range",
  "/api/dnsmasq/leases/search": "dnsmasq_leases_search",
  "/api/dnsmasq/service/status": "dnsmasq_service_status",
};

afterEach(() => {
  window.location.hash = "";
});

const body = (request: { body?: string } | undefined) =>
  JSON.parse(request?.body ?? "{}") as Record<string, unknown>;

test("a tag chosen in the filter narrows the ranges' search with tags[]", async () => {
  window.location.hash = "#dhcpranges";
  const sent = serveRecorded(RECORDED);
  render(<DnsmasqSettings />);
  expect(await screen.findByText("192.0.2.150")).toBeVisible();
  await screen.findByRole("option", { name: "labtag" });
  await userEvent.selectOptions(
    screen.getByRole("listbox", { name: "Tags & Interfaces" }),
    "labtag",
  );
  await waitFor(() =>
    expect(
      posted(sent, `${API}search_range`).some((request) => {
        const tags = body(request).tags;
        return (
          Array.isArray(tags) && tags.length === 1 && UUID.test(String(tags[0]))
        );
      }),
    ).toBe(true),
  );
});

test("the Hosts tab's import posts its CSV to upload_hosts", async () => {
  window.location.hash = "#hosts";
  const sent = serveRecorded(RECORDED, {
    [`${API}upload_hosts`]: () =>
      '{"validations":[],"inserted":1,"updated":0,"uuids":[]}',
  });
  render(<DnsmasqSettings />);
  expect(await screen.findByText("lab-ovr")).toBeVisible();
  expect(screen.getByRole("link", { name: "Export as csv" })).toHaveAttribute(
    "href",
    `${API}download_hosts`,
  );
  await userEvent.click(screen.getByRole("button", { name: "Import csv" }));
  const upload = await screen.findByRole("dialog", { name: "Import hosts" });
  const file = new File(
    ["hostname,domain,ip_address\nx,lab.internal,192.0.2.9\n"],
    "h.csv",
    {
      type: "text/csv",
    },
  );
  await userEvent.upload(within(upload).getByLabelText("File"), file);
  await userEvent.click(within(upload).getByRole("button", { name: "Import" }));
  await waitFor(() =>
    expect(posted(sent, `${API}upload_hosts`)).toHaveLength(1),
  );
  expect(body(posted(sent, `${API}upload_hosts`)[0])).toEqual({
    payload: "hostname,domain,ip_address\nx,lab.internal,192.0.2.9\n",
  });
});

test("the leases' IPv6 filter posts selected_protocol=ipv6", async () => {
  const sent = serveRecorded(RECORDED);
  render(<DnsmasqLeases />);
  expect(await screen.findByText("192.0.2.170")).toBeVisible();
  await userEvent.selectOptions(
    screen.getByRole("combobox", { name: "IPv4/IPv6" }),
    "IPv6",
  );
  await waitFor(() =>
    expect(
      posted(sent, "/api/dnsmasq/leases/search").some(
        (request) => body(request).selected_protocol === "ipv6",
      ),
    ).toBe(true),
  );
  // A lease no host reserves offers Add Reservation into settings#hosts.
  const row = screen.getByText("192.0.2.170").closest("tr");
  if (!row) throw new Error("no lease row");
  const add = within(row).getByRole("link", { name: "Add Reservation" });
  expect(add.getAttribute("href")).toMatch(
    /^\/ui\/dnsmasq\/settings#hosts\?ip=192\.0\.2\.170&/,
  );
});

test("a new range takes from the filter only what each field can hold", async () => {
  window.location.hash = "#dhcpranges";
  const sent = serveRecorded(RECORDED, {
    [`${API}add_range`]: () =>
      '{"result":"saved","uuid":"00000000-0000-4000-8000-0000000000aa"}',
  });
  render(<DnsmasqSettings />);
  expect(await screen.findByText("192.0.2.150")).toBeVisible();
  const tag = await screen.findByRole("option", { name: "labtag" });
  const filter = screen.getByRole("listbox", { name: "Tags & Interfaces" });
  await userEvent.selectOptions(filter, ["labtag", "LABDHCP"]);
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  await userEvent.click(
    await within(dialog).findByRole("button", { name: "Save" }),
  );
  await waitFor(() => expect(posted(sent, `${API}add_range`)).toHaveLength(1));
  const range = body(posted(sent, `${API}add_range`)[0]).range as Record<
    string,
    unknown
  >;
  // An interface field takes the interface; a tag field the tag; each one value.
  expect(range.interface).toBe("opt1");
  expect(range.set_tag).toBe(tag.getAttribute("value"));
});
