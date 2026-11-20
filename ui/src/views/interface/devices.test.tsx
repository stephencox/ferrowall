import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { InterfaceLagg } from "./lagg";
import { InterfaceVlan } from "./vlan";

/** The stock answers of `<prefix>_<case>` for each endpoint of `api`, and form `form`. */
function serve(api: string, form: string, prefix: string) {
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
    if (url === `${api}search_item` && method === "POST") return ok("search");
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
