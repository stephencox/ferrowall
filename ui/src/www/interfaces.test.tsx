import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { stubFetch, type Sent } from "../test/recorded";
import { Interfaces } from "./interfaces";

const PAGE = "/ferrowall/www/interfaces.php";

const pconfig = {
  if: "vtnet1",
  descr: "LABSTATIC",
  enable: false,
  lock: true,
  blockpriv: false,
  blockbogons: false,
  gateway_interface: false,
  promisc: false,
  spoofmac: null,
  mtu: null,
  mss: null,
  ipaddr: null,
  subnet: null,
  gateway: null,
  ipaddrv6: null,
  subnetv6: null,
  gatewayv6: null,
  hw_settings_overwrite: null,
  disablevlanhwfilter: null,
  type: "none",
  type6: "none",
  "track6-prefix-id--hex": "0",
};

function page(dirty: boolean) {
  return {
    if: "opt1",
    pconfig,
    types4: [
      ["none", "None"],
      ["staticv4", "Static IPv4"],
      ["dhcp", "DHCP"],
    ],
    types6: [
      ["none", "None"],
      ["staticv6", "Static IPv6"],
    ],
    gateways4: [],
    gateways6: [],
    media: ["autoselect"],
    hardware: true,
    mymac: null,
    pppid: 1,
    dirty,
  };
}

function serve() {
  let dirty = false;
  return stubFetch(({ url, method }) => {
    if (method === "GET" && url === `${PAGE}?if=opt1`)
      return new Response(JSON.stringify(page(dirty)));
    if (method === "GET" && url === `${PAGE}?if=nope`)
      return new Response(
        JSON.stringify({ redirect: "/ui/interfaces/assignment" }),
      );
    if (method === "POST") {
      dirty = true;
      return new Response(
        JSON.stringify({
          result: "saved",
          location: "/interfaces.php?if=opt1",
          failed_steps: [],
        }),
      );
    }
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[]) =>
  sent
    .filter((request) => request.method === "POST")
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

beforeEach(() =>
  window.history.replaceState({}, "", "/interfaces.php?if=opt1"),
);

test("the interface page saves a static address and applies", async () => {
  const sent = serve();
  render(<Interfaces />);
  expect(await screen.findByLabelText("Description")).toHaveValue("LABSTATIC");
  expect(screen.getByText("vtnet1")).toBeVisible();
  // Settings show once the interface is enabled, as the page's script shows them.
  expect(screen.queryByText("Generic configuration")).toBeNull();
  await userEvent.click(screen.getByLabelText("Enable Interface"));
  expect(screen.getByText("Generic configuration")).toBeVisible();
  expect(screen.getByText("Hardware settings")).toBeVisible();
  expect(screen.queryByText("Static IPv4 configuration")).toBeNull();
  await userEvent.selectOptions(
    screen.getByLabelText("IPv4 Configuration Type"),
    "staticv4",
  );
  expect(screen.getByText("Static IPv4 configuration")).toBeVisible();
  await userEvent.type(screen.getByLabelText("IPv4 address"), "192.0.2.10");
  await userEvent.selectOptions(
    screen.getByLabelText("Subnet bit count"),
    "24",
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent)).toHaveLength(1));
  expect(posted(sent)[0]).toMatchObject({
    if: "opt1",
    enable: "yes",
    lock: "yes",
    descr: "LABSTATIC",
    type: "staticv4",
    ipaddr: "192.0.2.10",
    subnet: "24",
    gateway: "none",
    type6: "none",
    Submit: "Save",
  });
  expect(posted(sent)[0]).not.toHaveProperty("blockpriv");
  // Saved: the page again, now with its Apply.
  expect(
    await screen.findByText(/The LABSTATIC configuration has been changed\./),
  ).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Apply changes" }));
  await waitFor(() => expect(posted(sent)).toHaveLength(2));
  expect(posted(sent)[1]).toEqual({ apply: "Apply changes", if: "opt1" });
});

test("an interface that isn't assigned goes to the assignments", async () => {
  serve();
  window.history.replaceState({}, "", "/interfaces.php?if=nope");
  render(<Interfaces />);
  await waitFor(() =>
    expect(window.location.pathname).toBe("/ui/interfaces/assignment"),
  );
});

function serveWith(
  changes: Record<string, unknown>,
  extra: Record<string, unknown> = {},
) {
  return stubFetch(({ url, method }) => {
    if (method === "GET" && url.startsWith(PAGE))
      return new Response(
        JSON.stringify({
          ...page(false),
          ...extra,
          pconfig: { ...pconfig, ...changes },
        }),
      );
    if (method === "POST")
      return new Response(
        JSON.stringify({
          result: "saved",
          location: "/interfaces.php?if=opt1",
          failed_steps: [],
        }),
      );
    return new Response("", { status: 404 });
  });
}

test("the dhcp section switches between basic advanced and file", async () => {
  const sent = serveWith({
    enable: true,
    type: "dhcp",
    adv_dhcp_pt_timeout: "",
    adv_dhcp_pt_reboot: "",
  });
  render(<Interfaces />);
  expect(await screen.findByText("DHCP client configuration")).toBeVisible();
  expect(screen.getByLabelText("Hostname")).toBeVisible();
  expect(screen.getByLabelText("Alias IPv4 address")).toBeVisible();
  expect(screen.queryByLabelText("Timeout")).toBeNull();
  await userEvent.click(screen.getByRole("radio", { name: "Advanced" }));
  // Basic's alias goes; the hostname is in both modes.
  expect(screen.queryByLabelText("Alias IPv4 address")).toBeNull();
  expect(screen.getByLabelText("Hostname")).toBeVisible();
  await userEvent.click(
    screen.getByRole("radio", { name: "OPNsense Default" }),
  );
  expect(screen.getByLabelText("Timeout")).toHaveValue("60");
  expect(screen.getByLabelText("Retry")).toHaveValue("15");
  expect(screen.getByLabelText("Initial Interval")).toHaveValue("1");
  // The stock preset's selector misses Reboot (upstream-php-bugs #21).
  expect(screen.getByLabelText("Reboot")).toHaveValue("");
  await userEvent.click(screen.getByRole("radio", { name: "Override" }));
  await userEvent.type(
    screen.getByLabelText("Configuration File Override"),
    "/etc/hosts",
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent)).toHaveLength(1));
  expect(posted(sent)[0]).toMatchObject({
    type: "dhcp",
    adv_dhcp_config_file_override: "file",
    adv_dhcp_config_file_override_path: "/etc/hosts",
    adv_dhcp_pt_values: "OPNsense",
  });
  expect(posted(sent)[0]).not.toHaveProperty("adv_dhcp_config_advanced");
});

test("a pppoe interface links to its point-to-point link", async () => {
  serveWith(
    { enable: true, type: "pppoe", ports: "vtnet2", if: "pppoe0" },
    {
      pppid: 0,
      types4: [
        ["none", "None"],
        ["pppoe", "PPPoE"],
      ],
    },
  );
  render(<Interfaces />);
  expect(await screen.findByText("Point-to-Point configuration")).toBeVisible();
  expect(screen.getByText("vtnet2")).toBeVisible();
  expect(screen.getByRole("link", { name: "Click here" })).toHaveAttribute(
    "href",
    "/interfaces_ppps_edit.php?id=0",
  );
});

test("each ipv6 type shows its section", async () => {
  const sent = serveWith(
    { enable: true, type6: "none", "idassoc6-prefix-id--hex": "0" },
    {
      types6: [
        ["none", "None"],
        ["dhcp6", "DHCPv6"],
        ["slaac", "SLAAC"],
        ["6rd", "6rd Tunnel"],
        ["idassoc6", "Identity association"],
        ["track6", "Track Interface (legacy)"],
      ],
      track6: [["opt2", "LABPPPOE"]],
    },
  );
  render(<Interfaces />);
  const type6 = await screen.findByLabelText("IPv6 Configuration Type");
  const sections: [string, string][] = [
    ["dhcp6", "DHCPv6 client configuration"],
    ["6rd", "6RD Rapid Deployment"],
    ["track6", "Track IPv6 Interface"],
    ["idassoc6", "IPv6 Identity Association"],
  ];
  for (const [kind, title] of sections) {
    await userEvent.selectOptions(type6, kind);
    expect(screen.getByText(title)).toBeVisible();
    for (const [, other] of sections.filter(([found]) => found !== kind))
      expect(screen.queryByText(other)).toBeNull();
  }
  await userEvent.selectOptions(type6, "slaac");
  for (const [, title] of sections)
    expect(screen.queryByText(title)).toBeNull();
  await userEvent.selectOptions(type6, "idassoc6");
  await userEvent.clear(screen.getByLabelText("Assign prefix ID"));
  await userEvent.type(screen.getByLabelText("Assign prefix ID"), "2");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent)).toHaveLength(1));
  // The parent select posts its only option, as a browser does.
  expect(posted(sent)[0]).toMatchObject({
    type6: "idassoc6",
    "idassoc6-interface": "opt2",
    "idassoc6-prefix-id--hex": "2",
  });
});

const radio = {
  base: "wtap0",
  modes: { "11b": ["1"] },
  channel_info: { "1": "2412 MHz@0.0/0" },
  hostap: false,
  adhoc: true,
  antennas: [],
  regdomains: [["fcc", "FCC"]],
  countries: [["NZ", "New Zealand", "fcc"]],
  cas: [],
  certs: [],
};

test("the wireless section offers the radio's modes and channels", async () => {
  const sent = serveWith(
    {
      enable: true,
      if: "wtap0_wlan1",
      mode: "adhoc",
      ssid: "lab",
      standard: "11b",
      channel: "1",
    },
    { wireless: radio },
  );
  render(<Interfaces />);
  expect(
    await screen.findByText(
      /Common wireless configuration - Settings apply to all wireless networks on wtap0/,
    ),
  ).toBeVisible();
  const standard = screen.getByLabelText("Standard");
  expect(
    within(standard)
      .getAllByRole("option")
      .map((o) => o.textContent),
  ).toEqual(["802.11b"]);
  const channel = screen.getByLabelText("Channel");
  expect(
    within(channel)
      .getAllByRole("option")
      .map((o) => o.textContent),
  ).toEqual(["Auto", "1 - 11b (2412 MHz@0.0/0)"]);
  // wtap can't be an access point: the mode offers what the radio's capabilities allow.
  const mode = screen.getByLabelText("Mode");
  expect(
    within(mode)
      .getAllByRole("option")
      .map((o) => o.textContent),
  ).toEqual(["Infrastructure (BSS)", "Ad-hoc (IBSS)"]);
  expect(screen.queryByLabelText("WPA Pre-Shared Key/EAP Password")).toBeNull();
  await userEvent.click(screen.getByLabelText("Enable WPA"));
  await userEvent.type(
    screen.getByLabelText("WPA Pre-Shared Key/EAP Password"),
    "lab-wifi-passphrase",
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posted(sent)).toHaveLength(1));
  expect(posted(sent)[0]).toMatchObject({
    mode: "adhoc",
    ssid: "lab",
    standard: "11b",
    channel: "1",
    wpa_enable: "yes",
    passphrase: "lab-wifi-passphrase",
    wpa_mode: "1",
    wpa_key_mgmt: "WPA-PSK",
    wpa_pairwise: "CCMP TKIP",
    wpa_group_rekey: "60",
    wpa_gmk_rekey: "3600",
    protmode: "off",
  });
});

test("a select with nothing to offer shows the stock picker's placeholder", async () => {
  serveWith(
    { enable: true, type6: "idassoc6" },
    {
      track6: [],
      types6: [
        ["none", "None"],
        ["idassoc6", "Identity association"],
      ],
    },
  );
  render(<Interfaces />);
  expect(await screen.findByText("IPv6 Identity Association")).toBeVisible();
  expect(screen.getByText("Nothing selected")).toBeVisible();
});

test("an apply whose backend step fails says so and keeps the banner", async () => {
  stubFetch(({ url, method }) => {
    if (method === "GET" && url.startsWith(PAGE))
      return new Response(JSON.stringify(page(true)));
    if (method === "POST")
      return new Response(
        JSON.stringify({
          result: "saved",
          location: "/interfaces.php?if=opt1",
          failed_steps: ["ferrowall interfaces apply"],
        }),
      );
    return new Response("", { status: 404 });
  });
  render(<Interfaces />);
  await userEvent.click(
    await screen.findByRole("button", { name: "Apply changes" }),
  );
  expect(await screen.findByText(/ferrowall interfaces apply/)).toBeVisible();
  expect(screen.getByRole("button", { name: "Apply changes" })).toBeVisible();
});
