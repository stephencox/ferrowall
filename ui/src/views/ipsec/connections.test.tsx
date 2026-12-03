import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { IpsecConnections } from "./connections";

const API = "/api/ipsec/connections/";
const FORMS = "/ferrowall/forms/OPNsense/IPsec/";

function serve(exists: () => boolean, search = (body: string) => body) {
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`ipsec_connections_${name}`).body, {
        status: 200,
      });
    const path = decodeURIComponent(url.replace(/\/$/, ""));
    const plain = path.replace(/[?].*$/, "").replace(/\/$/, "");
    for (const form of [
      "dialogConnection",
      "dialogLocal",
      "dialogRemote",
      "dialogChild",
      "dialogPool",
    ])
      if (plain === `${FORMS}${form}`)
        return new Response(
          JSON.stringify(recordedForm(`OPNsense/IPsec/${form}`)),
          { status: 200 },
        );
    if (plain === `${API}search_connection`)
      return new Response(search(recording("ipsec_connections_search").body), {
        status: 200,
      });
    if (plain === `${API}is_enabled`) return ok("is_enabled");
    if (plain === `${API}get_connection`) return ok("get_new");
    if (plain.startsWith(`${API}get_connection/`)) return ok("get");
    if (plain.startsWith(`${API}connection_exists/`))
      return new Response(JSON.stringify({ exists: exists() }), {
        status: 200,
      });
    if (plain.startsWith(`${API}set_connection`) && method === "POST")
      return new Response('{"result":"saved"}', { status: 200 });
    if (plain === `${API}search_local`) return ok("search_local_of");
    if (plain === `${API}search_remote`) return ok("search_remote_of");
    if (plain === `${API}search_child`) return ok("search_child");
    if (plain === `${API}get_local`) return ok("get_local_new_of");
    if (plain === "/api/ipsec/pools/search")
      return new Response(recording("ipsec_pools_search").body, {
        status: 200,
      });
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], start: string) =>
  sent.filter(
    (request) => request.url.startsWith(start) && request.method === "POST",
  );

test("the connection dialog shows its children once saved", async () => {
  let saved = false;
  const sent = serve(() => saved);
  render(<IpsecConnections />);
  expect(await screen.findByText("lab_ipsec_a")).toBeVisible();
  expect(screen.getByLabelText("Enable IPsec")).toBeChecked();
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  expect(
    await screen.findByRole("tab", { name: "Connections: [new]" }),
  ).toBeVisible();
  const description = await screen.findByLabelText("Description");
  await userEvent.type(description, "rec conn");
  expect(
    screen.getByRole("tab", { name: "Connections: rec conn" }),
  ).toBeVisible();
  // Not saved yet: the locals, remotes and children stay hidden.
  expect(screen.getByText("Local Authentication")).not.toBeVisible();
  saved = true;
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(posted(sent, `${API}set_connection`)).toHaveLength(1),
  );
  const body = JSON.parse(
    posted(sent, `${API}set_connection`)[0]?.body ?? "{}",
  ) as { connection: Record<string, unknown> };
  expect(body.connection).toMatchObject({
    description: "rec conn",
    uuid: "<uuid>",
  });
  await waitFor(() =>
    expect(screen.getByText("Local Authentication")).toBeVisible(),
  );
  expect(screen.getByText("Remote Authentication")).toBeVisible();
  // At first all of them, as the stock page's hidden grids search; then the connection's.
  await waitFor(() =>
    expect(
      posted(sent, `${API}search_local`).map(
        (request) =>
          (JSON.parse(request.body ?? "{}") as { connection?: string })
            .connection,
      ),
    ).toEqual(expect.arrayContaining(["", "<uuid>"])),
  );
});

test("the local dialog shows the fields of its auth", async () => {
  const sent = serve(() => true);
  render(<IpsecConnections />);
  const row = (await screen.findByText("lab_ipsec_a")).closest("tr");
  if (!row) throw new Error("no row");
  await userEvent.click(within(row).getByRole("button", { name: "Edit" }));
  await waitFor(() =>
    expect(screen.getByText("Local Authentication")).toBeVisible(),
  );
  const locals = screen.getByText("Local Authentication").closest("section");
  if (!locals) throw new Error("no locals");
  await userEvent.click(within(locals).getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  await within(dialog).findByLabelText("Authentication");
  expect(
    sent.some((request) =>
      /get_local\/\?connection=/.test(decodeURIComponent(request.url)),
    ),
  ).toBe(true);
  // Pre-Shared Key: neither the EAP ID nor the public keys.
  expect(within(dialog).queryByLabelText("EAP ID")).toBeNull();
  expect(within(dialog).queryByLabelText("Public Keys")).toBeNull();
  await userEvent.selectOptions(
    within(dialog).getByLabelText("Authentication"),
    "Public Key",
  );
  expect(within(dialog).getByLabelText("Public Keys")).toBeVisible();
  expect(within(dialog).queryByLabelText("EAP ID")).toBeNull();
});

test("a connection allowing IKEv1 is labelled so beside its description", async () => {
  // The recorded rows, the first as IKEv1 and the second as auto (version 0).
  serve(
    () => true,
    (body) =>
      body
        .replace('"version":"2"', '"version":"1"')
        .replace('"version":"2"', '"version":"0"'),
  );
  render(<IpsecConnections />);
  const first = (await screen.findByText("lab_ipsec_a")).closest("tr");
  const second = (await screen.findByText("lab_ipsec_b")).closest("tr");
  const third = (await screen.findByText("lab_ipsec_cert")).closest("tr");
  if (!first || !second || !third) throw new Error("no rows");
  expect(within(first).getByText("IKEv1 (deprecated)")).toBeVisible();
  expect(within(second).getByText("Allows deprecated IKEv1")).toBeVisible();
  expect(within(third).queryByText(/IKEv1/)).toBeNull();
});
