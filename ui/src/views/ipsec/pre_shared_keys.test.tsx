import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { IpsecPreSharedKeys } from "./pre_shared_keys";

const API = "/api/ipsec/pre_shared_keys/";
const FORM = "/ferrowall/forms/OPNsense/IPsec/dialogPSK";

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`ipsec_psk_${name}`).body, { status: 200 });
    const path = url.replace(/\/$/, "");
    if (path === FORM)
      return new Response(
        JSON.stringify(recordedForm("OPNsense/IPsec/dialogPSK")),
        { status: 200 },
      );
    if (path === `${FORM}/grid/dialogPSK`)
      return new Response(
        JSON.stringify(recordedForm("OPNsense/IPsec/dialogPSK", "grid")),
        { status: 200 },
      );
    if (path === `${API}search_item` && method === "POST") return ok("search");
    if (path === `${API}get_item`) return ok("get_new");
    if (path === `${API}add_item` && method === "POST") return ok("add");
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

test("a psk is saved", async () => {
  const sent = serve();
  render(<IpsecPreSharedKeys />);
  expect(await screen.findByText("lab_psk")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  await userEvent.type(
    await within(dialog).findByLabelText("Local Identifier"),
    "user@example.com",
  );
  await userEvent.type(
    within(dialog).getByLabelText("Pre-Shared Key"),
    "ui-test-psk",
  );
  await userEvent.selectOptions(within(dialog).getByLabelText("Type"), "EAP");
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent, `${API}add_item`)).toHaveLength(1));
  expect(posted(sent, `${API}add_item`)[0]).toMatchObject({
    preSharedKey: {
      ident: "user@example.com",
      Key: "ui-test-psk",
      keyType: "EAP",
    },
  });
});
