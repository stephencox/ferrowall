import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { TrustCrl } from "./crl";
import { TrustSettings } from "./settings";

const API = "/api/trust/crl/";

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    if (url === "/ferrowall/forms/OPNsense/Trust/dialogCrl")
      return ok(JSON.stringify(recordedForm("OPNsense/Trust/dialogCrl")));
    if (url === "/ferrowall/forms/OPNsense/Trust/settings")
      return ok(JSON.stringify(recordedForm("OPNsense/Trust/settings")));
    if (url === `${API}search/`)
      return ok(recording("trust_crl_search_after").body);
    if (url === `${API}get/6b3000000aaa1`)
      return ok(recording("trust_crl_get_after").body);
    if (url === `${API}set/6b3000000aaa1` && method === "POST")
      return ok(JSON.stringify({ status: "saved" }));
    if (url === "/api/trust/settings/get")
      return ok(recording("trust_settings_get").body);
    if (url === "/api/trust/settings/set" && method === "POST")
      return ok(JSON.stringify({ result: "saved" }));
    if (url === "/api/trust/settings/reconfigure" && method === "POST")
      return ok(JSON.stringify({ status: "ok" }));
    return new Response("", { status: 404 });
  });
}

const lastPost = (sent: Sent[], url: string) =>
  JSON.parse(
    sent
      .filter((request) => request.url === url && request.method === "POST")
      .at(-1)?.body ?? "{}",
  ) as Record<string, Record<string, unknown>>;

test("the revocation and settings pages load and save", async () => {
  const sent = serve();
  const { unmount } = render(<TrustCrl />);
  const row = (await screen.findByText("Lab CRL")).closest("tr");
  if (!row) throw new Error("no row");
  expect(within(row).getByText("CRL Lab CA")).toBeVisible();
  await userEvent.click(within(row).getByRole("button", { name: "Edit" }));
  const dialog = await screen.findByRole("dialog");
  expect(await within(dialog).findByLabelText("Serial")).toBeVisible();
  expect(within(dialog).queryByLabelText("CRL data")).toBeNull();
  // A certificate chosen under one reason leaves the others.
  const key = within(dialog).getByRole("button", { name: /Key Compromise/ });
  expect(key).toHaveTextContent("revoked.lab.internal");
  expect(document.getElementById("crl.revoked_reason_1")).toHaveValue([
    "6b3000000bbb1",
  ]);
  await userEvent.click(
    within(dialog).getByRole("button", { name: /Superseded/ }),
  );
  await userEvent.click(
    within(screen.getByRole("group", { name: /Superseded/ })).getByRole(
      "checkbox",
      {
        name: "revoked.lab.internal",
      },
    ),
  );
  await userEvent.keyboard("{Escape}");
  expect(key).toHaveTextContent("Nothing selected");
  expect(document.getElementById("crl.revoked_reason_1")).toHaveValue([]);
  await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(
      lastPost(sent, `${API}set/6b3000000aaa1`).crl?.revoked_reason_4,
    ).toBe("6b3000000bbb1"),
  );
  expect(lastPost(sent, `${API}set/6b3000000aaa1`).crl?.revoked_reason_1).toBe(
    "",
  );
  unmount();

  render(<TrustSettings />);
  const constraints = await screen.findByLabelText("Enable");
  expect(screen.queryByLabelText("MinProtocol")).toBeNull();
  await userEvent.click(constraints);
  expect(screen.getByLabelText("MinProtocol")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(
      sent.some((request) => request.url === "/api/trust/settings/reconfigure"),
    ).toBe(true),
  );
  const order = sent
    .filter((request) => request.method === "POST")
    .map((request) => request.url);
  expect(order.indexOf("/api/trust/settings/set")).toBeLessThan(
    order.indexOf("/api/trust/settings/reconfigure"),
  );
});
