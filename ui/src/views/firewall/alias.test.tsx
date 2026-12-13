import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { cardsOf, grids, phone } from "../../test/phone";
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
    const io = (name: string) =>
      new Response(recording(`firewall_alias_io_${name}`).body, {
        status: 200,
      });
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
    if (path === `${API}get_geo_ip`) return io("geoip");
    if (path === `${API}get_table_size`) return io("table_size");
    if (path === `${API}set_geo_ip` && method === "POST")
      return io("set_geo_ip_only");
    if (path === `${API}export` && method === "POST") return io("export");
    if (path === `${API}import` && method === "POST")
      return io("import_partly_invalid");
    if (path === `${API}update/geoip` && method === "POST")
      return new Response(
        JSON.stringify({ status: "ok", message: "Update completed" }),
        { status: 200 },
      );
    if (path === "/ferrowall/forms/OPNsense/Firewall/geoIPSettings")
      return new Response(
        JSON.stringify(recordedForm("OPNsense/Firewall/geoIPSettings")),
        { status: 200 },
      );
    return new Response("", { status: 404 });
  });
}

/** The lab's GeoIP alias has no source to fetch from, so the page first says so. */
async function dismissNotice() {
  const notice = await screen.findByRole("dialog", { name: "GeoIP" });
  await userEvent.click(within(notice).getByRole("button", { name: "Close" }));
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "GeoIP" })).toBeNull(),
  );
}

const posted = (sent: Sent[], url: string) =>
  sent
    .filter(
      (request) =>
        request.url.replace(/\/$/, "") === url && request.method === "POST",
    )
    .map((request) => JSON.parse(request.body ?? "{}") as unknown);

beforeEach(() => {
  window.history.replaceState({}, "", "/ui/firewall/alias");
  vi.stubGlobal(
    "URL",
    Object.assign(URL, {
      createObjectURL: () => "blob:x",
      revokeObjectURL: () => undefined,
    }),
  );
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(
    () => undefined,
  );
});

test("the alias page lists, edits and applies", async () => {
  const sent = serve();
  render(<FirewallAlias />);
  await dismissNotice();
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
  await dismissNotice();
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
  await dismissNotice();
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

test("the page opens the alias its hash names", async () => {
  serve();
  // 26.7.10: `triggerEditFor: getUrlHash('edit')`, past the tab's name.
  window.history.replaceState(
    {},
    "",
    `/ui/firewall/alias/index#aliases&edit=${HOSTS}`,
  );
  render(<FirewallAlias />);
  await dismissNotice();
  const dialog = await screen.findByRole("dialog", { name: "Edit Alias" });
  expect(await within(dialog).findByLabelText("Name")).toHaveValue("lab_hosts");
  window.history.replaceState({}, "", "/ui/firewall/alias/index");
});

test("the alias page imports, exports, updates and saves geoip", async () => {
  const sent = serve();
  render(<FirewallAlias />);
  // A GeoIP alias without a source configured: the page says so first.
  const notice = await screen.findByRole("dialog", { name: "GeoIP" });
  expect(
    within(notice).getByText(
      "In order to use GeoIP, you need to configure a source in the GeoIP settings tab",
    ),
  ).toBeVisible();
  await dismissNotice();
  expect(await screen.findByText("0% (36/6070500)")).toBeVisible();

  // Every alias exported, then a file with an invalid alias refused with its message.
  await userEvent.click(screen.getByRole("button", { name: "download" }));
  await waitFor(() => expect(posted(sent, `${API}export`)).toHaveLength(1));
  await userEvent.click(screen.getByRole("button", { name: "upload" }));
  const upload = await screen.findByRole("dialog", { name: "Import aliases" });
  expect(upload).not.toHaveClass("MuiDialog-paperFullScreen");
  const file = new File(
    [JSON.stringify({ aliases: { alias: { "file-e": { name: "imp_e" } } } })],
    "aliases.json",
    { type: "application/json" },
  );
  await userEvent.upload(within(upload).getByLabelText("Import file"), file);
  await userEvent.click(within(upload).getByRole("button", { name: "Import" }));
  expect(await within(upload).findByText("file-e.content")).toBeVisible();
  expect(
    within(upload).getByText(
      "Please note that none of the aliases provided are imported due to the errors above",
    ),
  ).toBeVisible();
  expect(posted(sent, `${API}import`)[0]).toEqual({
    data: { aliases: { alias: { "file-e": { name: "imp_e" } } } },
  });
  await userEvent.click(within(upload).getByRole("button", { name: "Close" }));

  // The GeoIP source is saved with Apply, before the reconfigure: 26.7.11 saves it with the
  // GeoIP-only setter (`set_geo_ip`), never the whole model's.
  await userEvent.click(screen.getByRole("tab", { name: "GeoIP settings" }));
  const url = await screen.findByLabelText("Url");
  await userEvent.type(url, "https://192.0.2.1/geoip.zip");
  await userEvent.click(screen.getByRole("tab", { name: "Actions" }));
  await userEvent.click(screen.getByRole("button", { name: "Update GeoIP" }));
  await waitFor(() =>
    expect(posted(sent, `${API}update/geoip`)).toHaveLength(1),
  );
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, `${API}reconfigure`)).toHaveLength(1),
  );
  expect(posted(sent, `${API}set_geo_ip`)[0]).toMatchObject({
    alias: { geoip: { url: "https://192.0.2.1/geoip.zip" } },
  });
  const order = sent
    .filter((request) => request.method === "POST")
    .map((request) => request.url.replace(/\/$/, ""));
  expect(order.indexOf(`${API}set_geo_ip`)).toBeLessThan(
    order.indexOf(`${API}reconfigure`),
  );
  expect(order).not.toContain(`${API}set`);
});

test("on a phone the type and category filters stack, as wide as the screen", async () => {
  // Below MUI's `sm` breakpoint: `(min-width:600px)` doesn't match.
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addListener: () => undefined,
    removeListener: () => undefined,
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
    dispatchEvent: () => false,
  }));
  serve();
  render(<FirewallAlias />);
  await dismissNotice();
  const row = (await screen.findByLabelText("Categories")).closest<HTMLElement>(
    ".MuiStack-root",
  );
  expect(row).toHaveStyle({ flexDirection: "column" });
  expect(row).toContainElement(screen.getByLabelText("Filter type"));
});

test("on a desktop the type and category filters share a row", async () => {
  serve();
  render(<FirewallAlias />);
  await dismissNotice();
  await screen.findByText("lab_hosts");
  const row = screen
    .getByLabelText("Categories")
    .closest<HTMLElement>(".MuiStack-root");
  expect(row).toHaveStyle({ flexDirection: "row" });
  expect(row).toContainElement(screen.getByLabelText("Filter type"));
});

test("a revisit shows the last aliases at once, while they are asked for again", async () => {
  serve();
  const { unmount } = render(<FirewallAlias />);
  await screen.findByText("lab_hosts");
  unmount();
  // The categories answer as before; the search waits.
  const answered = globalThis.fetch;
  vi.stubGlobal("fetch", (url: string, init?: RequestInit) =>
    url.startsWith(`${API}search_item`)
      ? new Promise<Response>(() => undefined)
      : answered(url, init),
  );
  render(<FirewallAlias />);
  // The page's own list_categories, sent first, no longer drops the kept list.
  expect(await screen.findByText("lab_hosts")).toBeVisible();
  expect(document.querySelector("[data-grid]")).toHaveAttribute(
    "data-refreshing",
  );
});

test("a revisit draws the kept aliases while the categories are asked for again", async () => {
  serve();
  const { unmount } = render(<FirewallAlias />);
  await screen.findByText("lab_hosts");
  unmount();
  // Neither the categories nor the search answer yet.
  const answered = globalThis.fetch;
  const sent: string[] = [];
  vi.stubGlobal("fetch", (url: string, init?: RequestInit) => {
    sent.push(url);
    return url.startsWith(`${API}search_item`) ||
      url.startsWith(`${API}list_categories`)
      ? new Promise<Response>(() => undefined)
      : answered(url, init);
  });
  render(<FirewallAlias />);
  // At once, with the kept categories among the filter's choices.
  expect(screen.getByText("lab_hosts")).toBeVisible();
  expect(document.querySelector("[data-grid]")).toHaveAttribute(
    "data-refreshing",
  );
  expect(
    within(screen.getByLabelText("Categories")).getByRole("option", {
      name: "lab_cat",
    }),
  ).toBeInTheDocument();
  // The categories are still asked for, fresh.
  expect(sent).toContain(`${API}list_categories`);
});

test("the search sends the phrase, page and size with the filters, as stock's adds them", async () => {
  const sent = serve();
  render(<FirewallAlias />);
  await dismissNotice();
  await screen.findByText("lab_hosts");
  await userEvent.selectOptions(screen.getByLabelText("Filter type"), ["host"]);
  await userEvent.selectOptions(screen.getByLabelText("Categories"), [
    "lab_cat",
  ]);
  await userEvent.type(screen.getByRole("searchbox"), "lab");
  await waitFor(
    () =>
      expect(posted(sent, `${API}search_item`).at(-1)).toEqual({
        current: 1,
        rowCount: 50,
        sort: {},
        searchPhrase: "lab",
        type: ["host"],
        category: ["<uuid>"],
      }),
    { timeout: 3000 },
  );
});

test("on a phone the import errors are cards under the note", async () => {
  phone();
  serve();
  render(<FirewallAlias />);
  await screen.findByRole("dialog", { name: "GeoIP" });
  await dismissNotice();
  await userEvent.click(await screen.findByRole("button", { name: "upload" }));
  const upload = await screen.findByRole("dialog", { name: "Import aliases" });
  expect(upload).toHaveClass("MuiDialog-paperFullScreen");
  const file = new File(
    [JSON.stringify({ aliases: { alias: { "file-e": { name: "imp_e" } } } })],
    "aliases.json",
    { type: "application/json" },
  );
  await userEvent.upload(within(upload).getByLabelText("Import file"), file);
  await userEvent.click(within(upload).getByRole("button", { name: "Import" }));
  await within(upload).findByText("file-e.content");
  const [list] = grids(upload);
  expect(list?.querySelector("table")).toBeNull();
  expect(cardsOf(list)).toHaveLength(1);
  expect(list).toHaveTextContent("Please note that none of the aliases");
});
