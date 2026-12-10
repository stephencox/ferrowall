import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { OpenVpnInstances } from "./instances";

const API = "/api/openvpn/instances/";
const FORMS = "/ferrowall/forms/OPNsense/OpenVPN/";

/** The stock answers recorded as `openvpn_instances_<case>`, and the two forms. */
function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`openvpn_instances_${name}`).body, {
        status: 200,
      });
    const path = url.replace(/\/$/, "");
    for (const form of ["dialogInstance", "dialogStaticKey"]) {
      if (path === `${FORMS}${form}`)
        return new Response(
          JSON.stringify(recordedForm(`OPNsense/OpenVPN/${form}`)),
          { status: 200 },
        );
      if (path === `${FORMS}${form}/grid/${form}`)
        return new Response(
          JSON.stringify(recordedForm(`OPNsense/OpenVPN/${form}`, "grid")),
          { status: 200 },
        );
    }
    if (path === `${API}search` && method === "POST") return ok("search");
    if (path === `${API}get`) return ok("get_new");
    if (path === `${API}search_static_key` && method === "POST")
      return ok("search_static_key");
    if (path === `${API}get_static_key`) return ok("get_static_key_new");
    if (path === `${API}gen_key/tls-crypt`) return ok("gen_key_tls_crypt");
    if (path === `${API}gen_key/tls-auth`) return ok("gen_key_tls_auth");
    if (path === `${API}gen_key/auth-token`) return ok("gen_key_auth_token");
    return new Response("", { status: 404 });
  });
}

const shown = (dialog: HTMLElement, label: string) =>
  within(dialog).queryByLabelText(label) !== null;

test("the instance dialog shows the fields of its role and type", async () => {
  serve();
  render(<OpenVpnInstances />);
  expect(await screen.findByText("lab_server")).toBeVisible();
  const [add] = screen.getAllByRole("button", { name: "Add" });
  if (!add) throw new Error("no Add button");
  await userEvent.click(add);
  const dialog = await screen.findByRole("dialog");
  // A new instance: a tun server.
  await waitFor(() => expect(shown(dialog, "Server (IPv4)")).toBe(true));
  expect(shown(dialog, "Remote")).toBe(false);
  expect(shown(dialog, "Bridge gateway")).toBe(false);
  expect(shown(dialog, "Username")).toBe(false);
  await userEvent.selectOptions(within(dialog).getByLabelText("Type"), "tap");
  expect(shown(dialog, "Bridge gateway")).toBe(true);
  expect(shown(dialog, "Server (IPv4)")).toBe(false);
  await userEvent.selectOptions(
    within(dialog).getByLabelText("Role"),
    "client",
  );
  expect(shown(dialog, "Remote")).toBe(true);
  expect(shown(dialog, "Username")).toBe(true);
  expect(shown(dialog, "Bridge gateway")).toBe(false);
  expect(shown(dialog, "Verify Client Certificate")).toBe(false);
  // Fields without a role class show whatever the role.
  expect(shown(dialog, "Description")).toBe(true);
});

test("a static key is generated into the dialog", async () => {
  const sent = serve();
  render(<OpenVpnInstances />);
  await userEvent.click(
    await screen.findByRole("tab", { name: "Static Keys" }),
  );
  expect(await screen.findByText("lab_tls")).toBeVisible();
  const add = screen.getAllByRole("button", { name: "Add" }).at(-1);
  if (!add) throw new Error("no Add button");
  await userEvent.click(add);
  const dialog = await screen.findByRole("dialog");
  // The new key's mode is crypt, which is tls-crypt to genkey.
  await userEvent.click(
    await within(dialog).findByRole("button", { name: "Generate new." }),
  );
  const key = within(dialog).getByLabelText("Static Key");
  await waitFor(() =>
    expect(key).toHaveValue(
      (
        JSON.parse(recording("openvpn_instances_gen_key_tls_crypt").body) as {
          key: string;
        }
      ).key,
    ),
  );
  await userEvent.selectOptions(within(dialog).getByLabelText("Mode"), "auth");
  await userEvent.click(
    within(dialog).getByRole("button", { name: "Generate new." }),
  );
  await waitFor(() =>
    expect(sent.map((request) => request.url)).toContain(
      `${API}gen_key/tls-auth`,
    ),
  );
});
