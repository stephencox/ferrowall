import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { WireguardGeneral } from "./general";

const API = "/api/wireguard/";

function serve() {
  return stubFetch(({ url, method }) => {
    const ok = (name: string) =>
      new Response(recording(`wireguard_${name}`).body, { status: 200 });
    const path = url.replace(/\/$/, "");
    const form = path.match(
      /^\/ferrowall\/forms\/OPNsense\/Wireguard\/(\w+)(\/grid\/\w+)?$/,
    );
    if (form?.[1])
      return new Response(
        JSON.stringify(
          recordedForm(
            `OPNsense/Wireguard/${form[1]}`,
            form[2] ? "grid" : "form",
          ),
        ),
        { status: 200 },
      );
    if (path === `${API}server/search_server` && method === "POST")
      return ok("server_search");
    if (path === `${API}server/get_server`) return ok("server_get_new");
    if (path === `${API}server/key_pair`) return ok("server_keypair");
    if (path === `${API}client/search_client` && method === "POST")
      return ok("client_search");
    if (path === `${API}client/list_servers`) return ok("client_list_servers");
    if (path === `${API}client/get_client`) return ok("client_get_new");
    if (path === `${API}client/psk`) return ok("client_psk");
    if (path === `${API}general/get`) return ok("general_get");
    if (path === `${API}general/set`) return ok("general_set_on");
    if (path === `${API}service/reconfigure`) return ok("service_reconfigure");
    return new Response("", { status: 404 });
  });
}

test("the instances tab generates a key pair into the dialog", async () => {
  const sent = serve();
  render(<WireguardGeneral tab="instances" />);
  expect(await screen.findByRole("cell", { name: "lab_wg_a" })).toBeVisible();
  // Role queries skip the hidden tabs: this is the instances grid's own Add.
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  await userEvent.click(
    await within(dialog).findByRole("button", {
      name: "Generate new keypair.",
    }),
  );
  await waitFor(() =>
    expect(within(dialog).getByLabelText("Public key")).toHaveValue(
      "masked-key",
    ),
  );
  expect(within(dialog).getByLabelText("Private key")).toHaveValue(
    "masked-key",
  );
  expect(sent.filter((r) => r.url.endsWith("server/key_pair"))).toHaveLength(1);
});

test("a peer's PSK is generated into its dialog", async () => {
  serve();
  render(<WireguardGeneral tab="peers" />);
  expect(await screen.findByText("lab_peer_b")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  await userEvent.click(
    await within(dialog).findByRole("button", { name: "Generate new psk." }),
  );
  await waitFor(() =>
    expect(within(dialog).getByLabelText("Pre-shared key")).toHaveValue(
      "masked-key",
    ),
  );
});

test("the peers grid filters by instance", async () => {
  const sent = serve();
  render(<WireguardGeneral tab="peers" />);
  expect(await screen.findByText("lab_peer_b")).toBeVisible();
  const filter = await screen.findByLabelText("Instances");
  await waitFor(() =>
    expect(within(filter).getAllByRole("option")).toHaveLength(3),
  );
  await userEvent.selectOptions(filter, "lab_wg_a");
  await waitFor(() => {
    const searches = sent.filter((r) => r.url.endsWith("client/search_client"));
    const last = JSON.parse(searches.at(-1)?.body ?? "{}") as Record<
      string,
      unknown
    >;
    expect(last.servers).toEqual(["<uuid>"]);
  });
  // The instances are listed once, after the grid's first load.
  expect(
    sent.filter((r) => r.url.endsWith("client/list_servers")),
  ).toHaveLength(1);
});

test("apply saves the switch, then reconfigures", async () => {
  const sent = serve();
  render(<WireguardGeneral tab="" />);
  expect(await screen.findByLabelText("Enable WireGuard")).toBeChecked();
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(sent.some((r) => r.url.endsWith("service/reconfigure"))).toBe(true),
  );
  const order = sent
    .map((r) => r.url)
    .filter(
      (url) =>
        url.endsWith("general/set") || url.endsWith("service/reconfigure"),
    );
  expect(order).toEqual([`${API}general/set`, `${API}service/reconfigure`]);
});
