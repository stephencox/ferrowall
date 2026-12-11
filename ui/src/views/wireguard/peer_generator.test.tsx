import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { WireguardGeneral } from "./general";

const API = "/api/wireguard/";

/** The stock answers, the builder's add answered by `add` (its recording's name). */
function serve(
  add = "builder_add",
  search = (body: string) => body,
  builder = (body: string) => body,
) {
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
    if (path.endsWith("search_server")) return ok("server_search");
    if (path.endsWith("search_client"))
      return new Response(search(recording("wireguard_client_search").body), {
        status: 200,
      });
    if (path === `${API}client/list_servers`) return ok("client_list_servers");
    if (path === `${API}client/get_client_builder`)
      return new Response(builder(recording("wireguard_builder_get").body), {
        status: 200,
      });
    if (path.startsWith(`${API}client/get_server_info/`))
      return ok("builder_info_a_set");
    if (path === `${API}server/key_pair`) return ok("server_keypair");
    if (path === `${API}client/psk`) return ok("client_psk");
    if (path === `${API}client/add_client_builder` && method === "POST")
      return ok(add);
    if (path.startsWith(`${API}server/set_server/`))
      return ok("builder_server_set");
    if (path === `${API}general/get`) return ok("general_get");
    return new Response("", { status: 404 });
  });
}

const CONFIG = [
  "[Interface]",
  "PrivateKey = masked-key",
  "Address = 203.0.113.4/32,2001:db8:a::3/128",
  "DNS = 198.18.0.53",
  "",
  "[Peer]",
  "PublicKey = uMq+8r/suFx8ZZSFZvMJcBhqm0IXwnP3G9QVJyqXBFM=",
  "PresharedKey = masked-key",
  "Endpoint = vpn.example.com:51830",
  "AllowedIPs = 0.0.0.0/0,::/0",
];

test("the generator builds the config with a fresh PSK and its QR code", async () => {
  // 26.7.11: each new peer gets a PSK (`client/psk`) with its key pair; the generator's
  // own "Generate new psk." button is gone.
  serve();
  render(<WireguardGeneral tab="configbuilder" />);
  const output = await screen.findByLabelText("Config");
  await waitFor(() => expect(output).toHaveValue(CONFIG.join("\n")));
  expect(screen.getByRole("img", { name: "QR code" })).toBeVisible();
  expect(
    screen.queryByRole("button", { name: "Generate new psk." }),
  ).toBeNull();
  await userEvent.type(screen.getByLabelText("Keepalive interval"), "25");
  await waitFor(() =>
    expect(output).toHaveValue(
      [...CONFIG, "PersistentKeepalive = 25"].join("\n"),
    ),
  );
});

test("with no instance the generator asks for `null`'s details and labels the QR code", async () => {
  // general.volt: `$("#configbuilder\\.servers").val()` is null with no instance, sent as
  // "null"; the QR code row's label is drawn with nothing to show.
  const sent = serve("builder_add", undefined, (body) => {
    const answer = JSON.parse(body) as {
      configbuilder: { servers: Record<string, unknown> };
    };
    answer.configbuilder.servers = {};
    return JSON.stringify(answer);
  });
  render(<WireguardGeneral tab="configbuilder" />);
  await screen.findByLabelText("Config");
  await waitFor(() =>
    expect(sent.map((request) => request.url)).toContain(
      `${API}client/get_server_info/null`,
    ),
  );
  expect(screen.getByText("QR code")).toBeVisible();
});

test("store remaps the address error", async () => {
  const sent = serve("builder_add_bad");
  render(<WireguardGeneral tab="configbuilder" />);
  const output = await screen.findByLabelText("Config");
  await waitFor(() => expect(output).toHaveValue(CONFIG.join("\n")));
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  // Shown on the address, where the stock page moves it.
  await waitFor(() =>
    expect(
      document.getElementById("help_block_configbuilder.address"),
    ).toHaveTextContent(
      "Please specify a valid network segment or IP address.",
    ),
  );
  expect(
    document.getElementById("help_block_configbuilder.tunneladdress"),
  ).toHaveTextContent("");
  const posted = sent.find((r) => r.url.endsWith("add_client_builder"));
  const body = JSON.parse(posted?.body ?? "{}") as {
    configbuilder: Record<string, string>;
  };
  expect(body.configbuilder).toEqual({
    enabled: "1",
    name: "",
    pubkey: "masked-key",
    // 26.7.10: not stored unless asked
    privkey: "",
    psk: "masked-key",
    tunneladdress: "203.0.113.4/32,2001:db8:a::3/128",
    keepalive: "",
    server: "<uuid>",
    endpoint: "vpn.example.com:51830",
  });
});

test("a stored peer with a new endpoint saves the instance, then starts over", async () => {
  const sent = serve();
  render(<WireguardGeneral tab="configbuilder" />);
  const output = await screen.findByLabelText("Config");
  await waitFor(() => expect(output).toHaveValue(CONFIG.join("\n")));
  const endpoint = screen.getByLabelText("Endpoint");
  await userEvent.clear(endpoint);
  await userEvent.type(endpoint, "vpn.example.org:51830");
  const builds = sent.filter((r) =>
    r.url.endsWith("get_client_builder"),
  ).length;
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(
      sent.filter((r) => r.url.endsWith("get_client_builder")).length,
    ).toBe(builds + 1),
  );
  const saved = sent.find((r) => r.url.includes("server/set_server/"));
  expect(JSON.parse(saved?.body ?? "{}")).toEqual({
    server: {
      endpoint: "vpn.example.org:51830",
      peer_dns: "198.18.0.53",
      allowed_ips: "0.0.0.0/0,::/0",
    },
  });
});

test("a private key is stored only when asked", async () => {
  const sent = serve();
  render(<WireguardGeneral tab="configbuilder" />);
  const output = await screen.findByLabelText("Config");
  await waitFor(() => expect(output).toHaveValue(CONFIG.join("\n")));
  await userEvent.click(
    screen.getByLabelText("Store private key on this firewall"),
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(sent.some((r) => r.url.endsWith("add_client_builder"))).toBe(true),
  );
  const posted = sent.find((r) => r.url.endsWith("add_client_builder"));
  const body = JSON.parse(posted?.body ?? "{}") as {
    configbuilder: Record<string, string>;
  };
  expect(body.configbuilder.privkey).toBe("masked-key");
});

test("cancel goes back to the peers", async () => {
  serve();
  render(<WireguardGeneral tab="configbuilder" />);
  await screen.findByLabelText("Config");
  await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(
    await screen.findByRole("tab", { name: "Peers", selected: true }),
  ).toBeVisible();
});

test("a peer with a stored key opens in the generator, its inputs hidden", async () => {
  // The first recorded peer, with a stored private key.
  serve("builder_add", (body) =>
    body.replace('"privkey":""', '"privkey":"stored-key"'),
  );
  render(<WireguardGeneral tab="peers" />);
  const open = await screen.findByRole("button", {
    name: "Open in peer generator",
  });
  await userEvent.click(open);
  const output = await screen.findByLabelText("Config");
  await waitFor(() =>
    expect((output as HTMLTextAreaElement).value).toContain(
      "PrivateKey = stored-key",
    ),
  );
  expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
  expect(screen.getByLabelText("Name")).toHaveAttribute("readonly");
});
