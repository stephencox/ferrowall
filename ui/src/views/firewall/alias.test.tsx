import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { recording, stubFetch, type Sent } from "../../test/recorded";
import { FirewallAlias } from "./alias";

const API = "/api/firewall/alias/";
const HOSTS = "7afba05f-28ca-4a5b-bc47-40734051d420";

/** The recorded search, its masked uuids given back: lab_hosts its own, the other stored
 * aliases one each (the dynamic aliases' names never were masked). */
function search() {
  const answer = JSON.parse(recording("firewall_alias_search").body) as {
    rows: Record<string, unknown>[];
  };
  answer.rows.forEach((row, at) => {
    if (row.uuid === "<uuid>")
      row.uuid =
        row.name === "lab_hosts"
          ? HOSTS
          : `00000000-0000-4000-8000-${String(at).padStart(12, "0")}`;
  });
  return new Response(JSON.stringify(answer), { status: 200 });
}

/** The stock answers recorded as `firewall_alias_<name>`. */
function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`firewall_alias_${name}`).body, { status: 200 });
    const path = url.replace(/\/$/, "");
    if (path === `${API}search_item` && method === "POST") return search();
    if (path === `${API}list_categories`) return ok("list_categories");
    if (path === `${API}list_network_aliases`)
      return ok("list_network_aliases");
    if (path === `${API}list_user_groups`) return ok("list_user_groups");
    if (path === `${API}list_countries`) return ok("list_countries");
    if (path === `${API}get_alias_u_u_i_d/lab_hosts`)
      return new Response(
        recording("firewall_alias_uuid").body.replace("<uuid>", HOSTS),
        { status: 200 },
      );
    if (path === `${API}get_item/${HOSTS}`) return ok("get_hosts");
    if (path === `${API}get_item`) return ok("get_new");
    if (path === `${API}set_item/${HOSTS}` && method === "POST")
      return ok("set_rename");
    if (path === `${API}add_item` && method === "POST") return ok("add_host");
    if (path === `${API}reconfigure` && method === "POST")
      return ok("reconfigure");
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], url: string) =>
  sent
    .filter(
      (request) =>
        request.url.replace(/\/$/, "") === url && request.method === "POST",
    )
    .map((request) => JSON.parse(request.body ?? "{}") as unknown);

beforeEach(() => window.history.replaceState({}, "", "/ui/firewall/alias"));

test("the alias page lists, edits and applies", async () => {
  const sent = serve();
  render(<FirewallAlias />);
  const hosts = (await screen.findByText("lab_hosts")).closest("tr");
  if (!hosts) throw new Error("no row");
  expect(within(hosts).getByText("Lab hosts")).toBeVisible();
  // The dynamic aliases show no content of their own, and have no commands.
  const bogons = screen.getByText("bogons").closest("tr");
  if (!bogons) throw new Error("no row");
  expect(within(bogons).getByText("dynamic")).toBeVisible();
  expect(within(bogons).queryByRole("button", { name: "Edit" })).toBeNull();

  await userEvent.click(within(hosts).getByRole("button", { name: "Edit" }));
  const dialog = await screen.findByRole("dialog");
  const description = within(dialog).getByLabelText("Description");
  await userEvent.clear(description);
  await userEvent.type(description, "Renamed hosts");
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(posted(sent, `${API}set_item/${HOSTS}`)).toHaveLength(1),
  );
  expect(posted(sent, `${API}set_item/${HOSTS}`)[0]).toMatchObject({
    alias: {
      name: "lab_hosts",
      type: "host",
      content: "192.0.2.10\n192.0.2.11-192.0.2.12\nlab.example",
      description: "Renamed hosts",
    },
  });

  await userEvent.click(await screen.findByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, `${API}reconfigure`)).toHaveLength(1),
  );
});

test("the type and category filters go with each search", async () => {
  const sent = serve();
  render(<FirewallAlias />);
  await screen.findByText("lab_hosts");
  await userEvent.selectOptions(screen.getByLabelText("Filter type"), [
    "host",
    "network",
  ]);
  await waitFor(() =>
    expect(posted(sent, `${API}search_item`).at(-1)).toMatchObject({
      type: ["host", "network"],
    }),
  );
});

test("the alias editor shows the content widget for each type", async () => {
  serve();
  render(<FirewallAlias />);
  await screen.findByText("lab_hosts");
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  const type = within(dialog).getByLabelText("Type");

  // A host alias is refreshed (DNS) and may need authorization; a port alias keeps no
  // statistics.
  await userEvent.selectOptions(type, "host");
  expect(within(dialog).getByText("Refresh Frequency")).toBeVisible();
  expect(within(dialog).getByLabelText("Authorization")).toBeVisible();
  expect(within(dialog).getByLabelText("Statistics")).toBeInTheDocument();
  await userEvent.selectOptions(type, "port");
  expect(within(dialog).queryByLabelText("Statistics")).toBeNull();
  expect(within(dialog).queryByText("Refresh Frequency")).toBeNull();

  // GeoIP: the countries by region, and the protocols beside the type.
  await userEvent.selectOptions(type, "geoip");
  expect(within(dialog).getByText("Region")).toBeVisible();
  expect(within(dialog).getByLabelText("Pacific")).toBeVisible();
  expect(within(dialog).getByLabelText("IPv4, IPv6")).toBeVisible();

  // A network group picks among the network aliases, an OpenVPN group among the groups.
  await userEvent.selectOptions(type, "networkgroup");
  const networks = within(dialog).getByLabelText("Network aliases");
  expect(
    within(networks).getByRole("option", { name: "lab_nets" }),
  ).toBeVisible();
  await userEvent.selectOptions(type, "authgroup");
  const groups = within(dialog).getByLabelText("Groups");
  expect(within(groups).getByRole("option", { name: "admins" })).toBeVisible();

  // An external alias expires its entries; a dynamic IPv6 host tracks an interface.
  await userEvent.selectOptions(type, "external");
  expect(within(dialog).getByLabelText("Expire")).toBeVisible();
  await userEvent.selectOptions(type, "dynipv6host");
  expect(within(dialog).getByLabelText("Interface")).toBeVisible();
});

test("the page opens the alias its path names", async () => {
  serve();
  window.history.replaceState({}, "", "/ui/firewall/alias/index/lab_hosts");
  render(<FirewallAlias />);
  const dialog = await screen.findByRole("dialog");
  expect(await within(dialog).findByLabelText("Name")).toHaveValue("lab_hosts");
});
