import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { InterfaceAssignment } from "./assignment";
import { InterfaceBridge } from "./bridge";
import { InterfaceGif } from "./gif";
import { InterfaceGre } from "./gre";
import { InterfaceLagg } from "./lagg";
import { InterfaceLoopback } from "./loopback";
import { InterfaceTap } from "./tap";
import { InterfaceVlan } from "./vlan";
import { InterfaceVxlan } from "./vxlan";
import { InterfaceWireless } from "./wireless";

/** The stock answers of `<prefix>_<case>` for each endpoint of `api`, and form `form`. */
function serve(
  api: string,
  form: string,
  prefix: string,
  search = "search_after",
) {
  const FORM = `/ferrowall/forms/OPNsense/Interfaces/${form}`;
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`${prefix}_${name}`).body, { status: 200 });
    if (url === FORM)
      return new Response(
        JSON.stringify(recordedForm(`OPNsense/Interfaces/${form}`)),
        { status: 200 },
      );
    if (url === `${FORM}/grid/${form}`)
      return new Response(
        JSON.stringify(recordedForm(`OPNsense/Interfaces/${form}`, "grid")),
        { status: 200 },
      );
    if (url.replace(/\/$/, "") === `${api}search_item` && method === "POST")
      return ok(search);
    if (url === `${api}get_item/`) return ok("get_new");
    if (url === `${api}add_item/` && method === "POST") return ok("add");
    if (url === `${api}reconfigure` && method === "POST")
      return ok("reconfigure");
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], url: string) =>
  sent
    .filter((request) => request.url === url && request.method === "POST")
    .map((request) => JSON.parse(request.body ?? "{}") as unknown);

test("the vlan and lagg pages list, add and apply", async () => {
  const API = "/api/interfaces/vlan_settings/";
  const sent = serve(API, "dialogVlan", "interfaces_vlan");
  const { unmount } = render(<InterfaceVlan />);
  const qinq = (await screen.findByText("qinq01")).closest("tr");
  if (!qinq) throw new Error("no row");
  expect(within(qinq).getByText("Lab QinQ")).toBeVisible();
  // A VLAN on vtnet1, by the parents the model offers.
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  await userEvent.selectOptions(
    await within(dialog).findByLabelText("Parent"),
    "vtnet1",
  );
  await userEvent.type(within(dialog).getByLabelText("VLAN tag"), "30");
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, `${API}add_item/`)).toHaveLength(1));
  expect(posted(sent, `${API}add_item/`)[0]).toMatchObject({
    vlan: { if: "vtnet1", tag: "30", vlanif: "" },
  });
  await userEvent.click(await screen.findByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, `${API}reconfigure`)).toHaveLength(1),
  );
  unmount();

  // A LAGG's dialog shows the rows of its protocol.
  const LAGG = "/api/interfaces/lagg_settings/";
  serve(LAGG, "dialogLagg", "interfaces_lagg");
  render(<InterfaceLagg />);
  const lagg0 = (await screen.findByText("lagg0")).closest("tr");
  if (!lagg0) throw new Error("no row");
  expect(within(lagg0).getByText("vtnet2 (52:54:00:12:34:58)")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const edit = await screen.findByRole("dialog");
  expect(
    await within(edit).findByLabelText("Fast timeout"),
  ).toBeInTheDocument();
  expect(within(edit).queryByLabelText("Primary interface")).toBeNull();
  await userEvent.selectOptions(
    within(edit).getByLabelText("Proto"),
    "failover",
  );
  expect(within(edit).queryByLabelText("Fast timeout")).toBeNull();
  expect(within(edit).getByLabelText("Primary interface")).toBeVisible();
});

test("each device page lists, edits and applies", async () => {
  for (const [name, Page, form, shown] of [
    ["bridge", InterfaceBridge, "dialogBridge", "Second bridge, STP"],
    ["gif", InterfaceGif, "dialogGif", "From the alias"],
    ["gre", InterfaceGre, "dialogGre", "From the alias"],
    // The device column, as loFormatter and vxlanFormatter draw it.
    ["loopback", InterfaceLoopback, "dialogLoopback", "lo2"],
    // The device name the model sets, tap0<deviceId>.
    ["tap", InterfaceTap, "dialogTap", "tap02"],
    ["vxlan", InterfaceVxlan, "dialogVxlan", "vxlan1"],
    ["wireless", InterfaceWireless, "dialogWireless", "Lab AP renamed"],
  ] as const) {
    const api = `/api/interfaces/${name}_settings/`;
    const sent = serve(api, form, `interfaces_${name}`);
    const { unmount } = render(<Page />);
    expect(await screen.findByText(shown)).toBeVisible();
    // The tunnel pages ask where a tunnel may start, as the stock pages do.
    expect(sent.some((request) => request.url === `${api}get_if_options`)).toBe(
      ["gif", "gre"].includes(name),
    );
    await userEvent.click(screen.getByRole("button", { name: "Add" }));
    expect(await screen.findByRole("dialog")).toBeVisible();
    await userEvent.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: "Cancel",
      }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Apply" }));
    await waitFor(() =>
      expect(posted(sent, `${api}reconfigure`)).toHaveLength(1),
    );
    unmount();
  }
});

test("the assignments page adds, relinks and applies", async () => {
  const API = "/api/interfaces/assignment/";
  const sent = serve(
    API,
    "dialogAssignment",
    "interfaces_assignment",
    "search_applied",
  );
  render(<InterfaceAssignment />);
  // The relinked interface, its device drawn by the grid's description.
  const opt1 = (await screen.findByText("LABOPT_relinked")).closest("tr");
  if (!opt1) throw new Error("no row");
  expect(within(opt1).getByText("vtnet2 (52:54:00:12:34:58)")).toBeVisible();
  // The status column: the device's plug, green for a device that's there.
  expect(opt1.querySelector('[data-testid="PowerIcon"]')).not.toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  await userEvent.selectOptions(
    await within(dialog).findByLabelText("Device"),
    "vtnet1",
  );
  await userEvent.type(within(dialog).getByLabelText("Description"), "LABOPT");
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, `${API}add_item/`)).toHaveLength(1));
  expect(posted(sent, `${API}add_item/`)[0]).toMatchObject({
    interface: { if: "vtnet1", descr: "LABOPT" },
  });
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, `${API}reconfigure`)).toHaveLength(1),
  );
});

test("the assignments page shows each type's own fields and a pending change", async () => {
  const API = "/api/interfaces/assignment/";
  const FORM = "/ferrowall/forms/OPNsense/Interfaces/dialogAssignment";
  stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`interfaces_assignment_${name}`).body, {
        status: 200,
      });
    if (url === FORM)
      return new Response(
        JSON.stringify(recordedForm("OPNsense/Interfaces/dialogAssignment")),
        { status: 200 },
      );
    if (url === `${FORM}/grid/dialogAssignment`)
      return new Response(
        JSON.stringify(
          recordedForm("OPNsense/Interfaces/dialogAssignment", "grid"),
        ),
        { status: 200 },
      );
    if (url.replace(/\/$/, "") === `${API}search_item` && method === "POST")
      return ok("search_relinked");
    if (url === `${API}get_item/lan`) return ok("get_lan");
    if (url === `${API}pending`)
      return new Response('{"status":"pending"}', { status: 200 });
    return new Response("", { status: 404 });
  });
  render(<InterfaceAssignment />);
  expect(
    await screen.findByText(/Apply the pending changes in order for them/),
  ).toBeVisible();
  // ipv4typeformatter: LAN's static address rather than its type.
  const lan = (await screen.findByText("10.0.2.15/24")).closest("tr");
  if (!lan) throw new Error("no row");
  await userEvent.click(within(lan).getByRole("button", { name: "Edit" }));
  const dialog = await screen.findByRole("dialog");
  expect(await within(dialog).findByLabelText("IPv4 address")).toBeVisible();
  // The DHCP rows are hidden for a static type, as are the hardware rows until the
  // overwrite is on.
  expect(within(dialog).queryByLabelText("Hostname")).toBeNull();
  expect(within(dialog).queryByLabelText("Hardware CRC")).toBeNull();
  await userEvent.click(
    within(dialog).getByLabelText("Overwrite global settings"),
  );
  expect(within(dialog).getByText("Hardware CRC")).toBeVisible();
});
