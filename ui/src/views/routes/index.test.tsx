import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { RoutesIndex } from "./index";

const API = "/api/routes/routes/";
const FORM = "/ferrowall/forms/OPNsense/Routes/dialogEditRoute";

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    if (url === FORM)
      return ok(
        JSON.stringify(recordedForm("OPNsense/Routes/dialogEditRoute")),
      );
    if (url === `${FORM}/grid/dialogEditRoute`)
      return ok(
        JSON.stringify(recordedForm("OPNsense/Routes/dialogEditRoute", "grid")),
      );
    if (url === `${API}searchroute/` && method === "POST")
      return ok(recording("routes_search").body);
    if (url === `${API}getroute/`) return ok(recording("routes_get_new").body);
    if (url === `${API}addroute/` && method === "POST")
      return ok(recording("routes_add").body);
    if (url.startsWith(`${API}toggleroute/`) && method === "POST")
      return ok(recording("routes_toggle").body);
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], url: string) =>
  sent.filter((request) => request.url === url && request.method === "POST");

test("the routes page lists, adds and toggles", async () => {
  const sent = serve();
  render(<RoutesIndex />);
  const second = (await screen.findByText("Second")).closest("tr");
  if (!second) throw new Error("no row");
  expect(within(second).getByText("10.8.0.0/24")).toBeVisible();
  expect(within(second).getByText("RT_GW - 10.0.2.2")).toBeVisible();
  expect(
    screen.getByText(/Do not enter static routes for networks assigned/),
  ).toBeVisible();
  // The row's toggle (it is off) posts the toggle for it.
  const toggle = within(second).getByRole("checkbox", { name: "Enabled" });
  expect(toggle).not.toBeChecked();
  await userEvent.click(toggle);
  await waitFor(() =>
    expect(posted(sent, `${API}toggleroute/<uuid>`)).toHaveLength(1),
  );
  // A new route, through the gateway list configd gave.
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  await userEvent.type(
    await within(dialog).findByLabelText("Network Address"),
    "10.7.0.0/24",
  );
  await userEvent.selectOptions(
    within(dialog).getByLabelText("Gateway"),
    "RT_GW",
  );
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, `${API}addroute/`)).toHaveLength(1));
  expect(JSON.parse(posted(sent, `${API}addroute/`)[0]?.body ?? "{}")).toEqual({
    route: {
      network: "10.7.0.0/24",
      gateway: "RT_GW",
      descr: "",
      enabled: "1",
    },
  });
});
