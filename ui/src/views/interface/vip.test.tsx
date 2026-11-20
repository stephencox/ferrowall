import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import type { FormGrid } from "../../forms/types";
import { InterfaceVip, modeFormatter } from "./vip";

const API = "/api/interfaces/vip_settings/";
const FORM = "/ferrowall/forms/OPNsense/Interfaces/dialogVip";

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`interfaces_vip_${name}`).body, { status: 200 });
    if (url === FORM)
      return new Response(
        JSON.stringify(recordedForm("OPNsense/Interfaces/dialogVip")),
        { status: 200 },
      );
    if (url === `${FORM}/grid/dialogVip`)
      return new Response(
        JSON.stringify(recordedForm("OPNsense/Interfaces/dialogVip", "grid")),
        { status: 200 },
      );
    if (url === `${API}search_item/` && method === "POST") return ok("search");
    if (url === `${API}get_item/`) return ok("get_new");
    if (url === `${API}get_unused_vhid`) return ok("unused_vhid");
    return new Response("", { status: 404 });
  });
}

const searches = (sent: Sent[]) =>
  sent
    .filter((request) => request.url === `${API}search_item/`)
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

test("the vip page adds a carp vip with a free vhid", async () => {
  const sent = serve();
  render(<InterfaceVip tab="" />);
  // The CARP VIP's VHID shows; the alias row's VHID cell is empty only for other modes.
  const carp = (await screen.findByText("Lab CARP")).closest("tr");
  if (!carp) throw new Error("no row");
  expect(within(carp).getByText(/^1 \(freq\./)).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  // An IP alias: no password, no VHID button.
  expect(within(dialog).queryByLabelText("Password")).toBeNull();
  expect(
    within(dialog).queryByRole("button", { name: "Select an unassigned VHID" }),
  ).toBeNull();
  await userEvent.selectOptions(within(dialog).getByLabelText("Mode"), "carp");
  expect(within(dialog).getByLabelText("Password")).toBeVisible();
  await userEvent.click(
    within(dialog).getByRole("button", { name: "Select an unassigned VHID" }),
  );
  await waitFor(() =>
    expect(within(dialog).getByLabelText("VHID Group")).toHaveValue("2"),
  );
  // The type filter posts `mode` with the search.
  await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
  await userEvent.selectOptions(screen.getByLabelText("Filter type"), "carp");
  await waitFor(() =>
    expect(searches(sent).at(-1)).toMatchObject({ mode: ["carp"] }),
  );
});

test("a search hash filters the grid", async () => {
  const sent = serve();
  render(<InterfaceVip tab="search=10.0.2.241" />);
  await waitFor(() =>
    expect(searches(sent)[0]).toMatchObject({ searchPhrase: "10.0.2.241" }),
  );
});

test("a mode column shows only for its modes, a boolean as an icon", () => {
  const grid = recordedForm(
    "OPNsense/Interfaces/dialogVip",
    "grid",
  ) as FormGrid;
  const column = (id: string) => {
    const found = grid.fields.find((field) => field["column-id"] === id);
    if (!found) throw new Error(`no column ${id}`);
    return found;
  };
  const format = modeFormatter(grid);
  // A proxy ARP VIP has no VHID group to show; a CARP one does.
  expect(format({ mode: "proxyarp", vhid_txt: "3" }, column("vhid_txt"))).toBe(
    "",
  );
  expect(format({ mode: "carp", vhid_txt: "3" }, column("vhid_txt"))).toBe("3");
  const { container } = render(
    <>{format({ mode: "proxyarp", noexpand: "1" }, column("noexpand"))}</>,
  );
  expect(container.querySelector('[data-value="1"]')).not.toBeNull();
});
