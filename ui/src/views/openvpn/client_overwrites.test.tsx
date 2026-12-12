import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { OpenVpnClientOverwrites } from "./client_overwrites";

const API = "/api/openvpn/client_overwrites/";
const FORM = "/ferrowall/forms/OPNsense/OpenVPN/dialogCSO";

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`openvpn_cso_${name}`).body, { status: 200 });
    const path = url.replace(/\/$/, "");
    if (path === FORM)
      return new Response(
        JSON.stringify(recordedForm("OPNsense/OpenVPN/dialogCSO")),
        { status: 200 },
      );
    if (path === `${FORM}/grid/dialogCSO`)
      return new Response(
        JSON.stringify(recordedForm("OPNsense/OpenVPN/dialogCSO", "grid")),
        { status: 200 },
      );
    if (path === `${API}search` && method === "POST") return ok("search");
    if (path === `${API}get`) return ok("get_new");
    if (path === `${API}add` && method === "POST") return ok("add");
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

test("the override dialog lists the servers and saves", async () => {
  const sent = serve();
  render(<OpenVpnClientOverwrites />);
  const row = (await screen.findByText("lab_ovpn_user")).closest("tr");
  if (!row) throw new Error("no row");
  expect(within(row).getByText("lab_cso")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  await userEvent.click(
    await within(dialog).findByRole("button", { name: /Servers/ }),
  );
  // The recording's server options, both masked to one uuid key: the last label is left.
  await userEvent.click(
    within(screen.getByRole("group", { name: "Servers" })).getByRole(
      "checkbox",
      {
        name: "lab_tap (1196 / UDP)",
      },
    ),
  );
  await userEvent.keyboard("{Escape}");
  await userEvent.type(
    within(dialog).getByLabelText("Common name"),
    "rec_user",
  );
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, `${API}add`)).toHaveLength(1));
  expect(posted(sent, `${API}add`)[0]).toMatchObject({
    cso: { servers: "<uuid>", common_name: "rec_user" },
  });
});
