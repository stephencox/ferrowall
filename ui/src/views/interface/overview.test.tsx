import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { cardsOf, grids, phone } from "../../test/phone";
import { recording, stubFetch } from "../../test/recorded";
import { InterfaceOverview } from "./overview";

const API = "/api/interfaces/overview/";

test("the overview lists, shows details and offers the export", async () => {
  const sent = stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`interfaces_overview_${name}`).body, {
        status: 200,
      });
    if (url === `${API}interfaces_info` && method === "POST")
      return ok("info_assigned");
    if (url === `${API}get_interface/vtnet0`) return ok("get_lan");
    return new Response("", { status: 404 });
  });
  render(<InterfaceOverview />);
  const lan = (await screen.findByText("LAN (lan)")).closest("tr");
  if (!lan) throw new Error("no row");
  expect(within(lan).getByText("10.0.2.15/24")).toBeVisible();
  expect(within(lan).getByText("static")).toBeVisible();
  // 26.7.10: each family's link type and addresses, LAN's IPv6 tracking another interface.
  expect(
    screen.getAllByRole("columnheader").map((header) => header.textContent),
  ).toEqual(
    expect.arrayContaining([
      "IPv4 Link Type",
      "IPv4 Addresses",
      "IPv6 Link Type",
      "IPv6 Addresses",
    ]),
  );
  expect(within(lan).getByText("idassoc6")).toBeVisible();
  // A disabled one's plug shows no state colour.
  const plug = screen.getAllByLabelText(/\(disabled\)$/)[0];
  expect(plug?.getAttribute("class")).not.toMatch(
    /MuiSvgIcon-color(Success|Error)/,
  );
  // vtnet2 has no interface: no settings or rules, only its details.
  const vtnet2 = screen.getByText("vtnet2").closest("tr");
  if (!vtnet2) throw new Error("no row");
  expect(within(vtnet2).getByText("Unassigned Interface")).toBeVisible();
  expect(within(vtnet2).queryByRole("button", { name: "Settings" })).toBeNull();
  expect(
    within(lan).getByRole("button", { name: "Firewall Rules" }),
  ).toBeVisible();
  // LAN's link type is static: nothing to reload.
  expect(within(lan).queryByRole("button", { name: "Reload" })).toBeNull();
  await userEvent.click(within(lan).getByRole("button", { name: "Details" }));
  const dialog = await screen.findByRole("dialog");
  expect(dialog).not.toHaveClass("MuiDialog-paperFullScreen");
  expect(within(dialog).getByText("MAC Address")).toBeVisible();
  expect(within(dialog).getByText("Flags")).toBeVisible();
  await waitFor(() =>
    expect(
      sent.some((request) => request.url === `${API}get_interface/vtnet0`),
    ).toBe(true),
  );
  await userEvent.click(within(dialog).getByRole("button", { name: "Close" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(
    screen.getByRole("button", { name: "Download overview (json)" }),
  ).toBeVisible();
});

test("on a phone an interface's details fill the screen", async () => {
  phone();
  stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`interfaces_overview_${name}`).body, {
        status: 200,
      });
    if (url === `${API}interfaces_info` && method === "POST")
      return ok("info_assigned");
    if (url === `${API}get_interface/vtnet0`) return ok("get_lan");
    return new Response("", { status: 404 });
  });
  render(<InterfaceOverview />);
  await screen.findAllByText("LAN (lan)");
  const lan = cardsOf(grids()[0]).find((card) =>
    card.textContent?.includes("LAN (lan)"),
  );
  if (!lan) throw new Error("no card");
  await userEvent.click(within(lan).getByRole("button", { name: "Details" }));
  const dialog = await screen.findByRole("dialog");
  expect(dialog).toHaveClass("MuiDialog-paperFullScreen");
  expect(within(dialog).getByText("MAC Address")).toBeVisible();
});
