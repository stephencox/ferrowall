import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { HostdiscoverySettings } from "../hostdiscovery/settings";
import { InterfaceNeighbor } from "./neighbor";
import { InterfaceSettings } from "./settings";

const forms = (url: string) => {
  const found =
    /^\/ferrowall\/forms\/OPNsense\/(\w+)\/(\w+)(\/grid\/\w+)?$/.exec(url);
  if (!found) return undefined;
  const [, module, form, grid] = found;
  return new Response(
    JSON.stringify(
      recordedForm(`OPNsense/${module}/${form}`, grid ? "grid" : "form"),
    ),
    { status: 200 },
  );
};

const posts = (sent: Sent[], url: string) =>
  sent
    .filter((request) => request.url === url && request.method === "POST")
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

test("the settings, neighbor and discovery pages load and save", async () => {
  const S = "/api/interfaces/settings/";
  let sent = stubFetch(({ url }) => {
    const ok = (name: string) =>
      new Response(recording(name).body, { status: 200 });
    if (url === `${S}get`) return ok("interfaces_settings_get");
    if (url === `${S}set`) return ok("interfaces_settings_set");
    if (url === `${S}reconfigure`) return ok("interfaces_settings_reconfigure");
    return forms(url) ?? new Response("", { status: 404 });
  });
  const { unmount } = render(<InterfaceSettings />);
  const duid = await screen.findByLabelText("System DHCP Unique Identifier");
  // A new LL DUID, from the get's `duids`, fills the field.
  await userEvent.click(
    screen.getByRole("button", { name: "Insert a new LL DUID" }),
  );
  expect(duid).toHaveValue("00:03:00:01:52:54:00:12:34:56");
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() => expect(posts(sent, `${S}reconfigure`)).toHaveLength(1));
  expect(posts(sent, `${S}set`)[0]).toMatchObject({
    settings: { dhcp6_duid: "00:03:00:01:52:54:00:12:34:56" },
  });
  unmount();

  // The neighbors, each of origin manual, so each with its edit command.
  const N = "/api/interfaces/neighbor_settings/";
  stubFetch(({ url, method }) => {
    if (url === `${N}search_item` && method === "POST")
      return new Response(recording("interfaces_neighbor_search").body, {
        status: 200,
      });
    return forms(url) ?? new Response("", { status: 404 });
  });
  const second = render(<InterfaceNeighbor />);
  expect(
    await screen.findByRole("columnheader", { name: "Origin" }),
  ).toBeVisible();
  const lab = (await screen.findByText("Lab ARP")).closest("tr");
  if (!lab) throw new Error("no row");
  expect(within(lab).getByText("manual")).toBeVisible();
  expect(within(lab).getByRole("button", { name: "Edit" })).toBeVisible();
  second.unmount();

  // The hosts tab: newest first unless sorted, named by interface; no Apply there.
  const H = "/api/hostdiscovery/";
  sent = stubFetch(({ url }) => {
    const ok = (name: string) =>
      new Response(recording(name).body, { status: 200 });
    if (url === `${H}settings/get`) return ok("hostdiscovery_get");
    if (url === `${H}service/status`) return ok("hostdiscovery_status");
    if (url === `${H}service/search`) return ok("hostdiscovery_search");
    // A name for one address; another resolving to itself, shown as no name.
    if (url.startsWith("/api/diagnostics/dns/reverse_lookup"))
      return new Response(
        JSON.stringify({ "10.0.2.15": "fw.lab", "10.0.2.2": "10.0.2.2" }),
        { status: 200 },
      );
    return forms(url) ?? new Response("", { status: 404 });
  });
  render(<HostdiscoverySettings tab="hosts" />);
  expect((await screen.findAllByText("LAN")).length).toBeGreaterThan(0);
  // 26.7.10: each address's hostname, looked up 50 addresses a call.
  expect(screen.getByRole("columnheader", { name: "Hostname" })).toBeVisible();
  const named = (await screen.findByText("fw.lab")).closest("tr");
  expect(named).toHaveTextContent("10.0.2.15");
  const lookups = sent.filter(({ url }) =>
    url.startsWith("/api/diagnostics/dns/reverse_lookup"),
  );
  expect(lookups).toHaveLength(1);
  expect(decodeURIComponent(lookups[0]?.url ?? "")).toContain(
    "address[]=10.0.2.15",
  );
  const self = screen.getAllByText("10.0.2.2")[0]?.closest("tr");
  expect(self?.textContent).not.toContain("10.0.2.210.0.2.2");
  expect(posts(sent, `${H}service/search`)[0]).toMatchObject({
    sort: { last_seen: "desc" },
  });
  expect(screen.queryByRole("button", { name: "Apply" })).toBeNull();
});
