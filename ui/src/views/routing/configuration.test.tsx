import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { RoutingConfiguration } from "./configuration";
import { RoutingGroups } from "./groups";

const API = "/api/routing/settings/";
const GROUPS = "/api/routing/group_settings/";

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    if (url === "/ferrowall/forms/OPNsense/Routing/dialogEditGateway")
      return ok(
        JSON.stringify(recordedForm("OPNsense/Routing/dialogEditGateway")),
      );
    if (
      url ===
      "/ferrowall/forms/OPNsense/Routing/dialogEditGateway/grid/dialogEditGateway"
    )
      return ok(
        JSON.stringify(
          recordedForm("OPNsense/Routing/dialogEditGateway", "grid"),
        ),
      );
    if (url === "/ferrowall/forms/OPNsense/Routing/dialogEditGatewayGroup")
      return ok(
        JSON.stringify(recordedForm("OPNsense/Routing/dialogEditGatewayGroup")),
      );
    if (
      url ===
      "/ferrowall/forms/OPNsense/Routing/dialogEditGatewayGroup/grid/dialogEditGatewayGroup"
    )
      return ok(
        JSON.stringify(
          recordedForm("OPNsense/Routing/dialogEditGatewayGroup", "grid"),
        ),
      );
    if (url === `${API}search_gateway/` && method === "POST")
      return ok(recording("routing_search_two").body);
    if (url === `${API}get_gateway/<uuid>`)
      return ok(recording("routing_get_lan").body);
    if (url.startsWith(`${API}toggle_gateway/`) && method === "POST")
      return ok(recording("routing_toggle_far").body);
    if (url === `${GROUPS}search` && method === "POST")
      return ok(recording("routing_group_search_after").body);
    if (url === `${GROUPS}get/<uuid>`)
      return ok(recording("routing_group_get").body);
    return new Response("", { status: 404 });
  });
}

test("the gateway pages list status and edit", async () => {
  const sent = serve();
  const { unmount } = render(<RoutingConfiguration tab="" />);
  const lan = (await screen.findByText("Lab router")).closest("tr");
  const far = (await screen.findByText("Off the subnet")).closest("tr");
  if (!lan || !far) throw new Error("no rows");
  // The active default gateway, upstream, and its status as the view draws them.
  expect(within(lan).getByText("(active)")).toBeVisible();
  expect(within(lan).getByText("(upstream)")).toBeVisible();
  expect(within(lan).getByText("LAN")).toBeVisible();
  expect(within(lan).getByText("IPv4")).toBeVisible();
  expect(within(lan).getByTitle("Online")).toBeVisible();
  expect(within(far).getByTitle("Misconfigured Gateway IP")).toBeVisible();
  // The toggle posts the state it sets, as the view's data-value does.
  expect(within(lan).getByRole("button", { name: "Disable" })).toBeVisible();
  await userEvent.click(within(far).getByRole("button", { name: "Disable" }));
  expect(
    sent.some(
      (request) =>
        request.method === "POST" &&
        request.url === `${API}toggle_gateway/<uuid>/0`,
    ),
  ).toBe(true);
  await userEvent.click(within(lan).getByRole("button", { name: "Edit" }));
  const dialog = await screen.findByRole("dialog");
  expect(await within(dialog).findByLabelText("Name")).toHaveValue("LAN_GW");
  // Monitoring is off: its options are hidden.
  expect(within(dialog).queryByLabelText("Monitor IP")).toBeNull();
  await userEvent.click(
    within(dialog).getByLabelText("Disable Gateway Monitoring"),
  );
  expect(within(dialog).getByLabelText("Monitor IP")).toBeVisible();
  unmount();

  render(<RoutingGroups />);
  const pair = (await screen.findByText("Pair")).closest("tr");
  if (!pair) throw new Error("no group");
  expect(within(pair).getByText("Tier 1")).toBeVisible();
  expect(within(pair).getByText("Tier 3")).toBeVisible();
  expect(within(pair).queryByText("Tier 2")).toBeNull();
  expect(
    within(pair).getByTitle(/^Offline \(Loss ~ \| Delay ~ \| stddev ~\)$/),
  ).toBeVisible();
  expect(
    screen.getByText(/Remember to use these Gateway Groups in firewall rules/),
  ).toBeVisible();
});
