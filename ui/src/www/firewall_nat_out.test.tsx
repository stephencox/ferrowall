import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { stubFetch, type Sent } from "../test/recorded";
import { FirewallNatOut, FirewallNatOutEdit } from "./firewall_nat_out";

const LIST = "/ferrowall/www/firewall_nat_out.php";
const EDIT = "/ferrowall/www/firewall_nat_out_edit.php";

interface Case {
  posted: [string, string][];
  input_errors: string[];
}

const recorded = import.meta.glob<Case>(
  "../../../crates/ferrowall-api/testdata/legacy/nat_out_*.json",
  { eager: true, import: "default" },
);

function stock(name: string): Case {
  const found =
    recorded[
      `../../../crates/ferrowall-api/testdata/legacy/nat_out_${name}.json`
    ];
  if (!found) throw new Error(`no recording nat_out_${name}`);
  return found;
}

/** A recorded post as the page's JSON: `name[]` fields as lists. */
function posted(name: string): Record<string, unknown> {
  const body: Record<string, unknown> = {};
  for (const [key, value] of stock(name).posted) {
    const list = key.endsWith("[]") ? key.slice(0, -2) : undefined;
    if (list)
      body[list] = [...((body[list] as string[] | undefined) ?? []), value];
    else body[key] = value;
  }
  return body;
}

const posts = (sent: Sent[], url: string) =>
  sent
    .filter((request) => request.method === "POST" && request.url === url)
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

const text = (label: string) => ({ kind: "text", label });

const rule = (id: number, descr: string, extra = {}) => ({
  id,
  disabled: false,
  muted: false,
  category: "",
  interface: "LAN",
  source: { ...text("lab_group net"), not: false },
  sourceport: { ...text("*"), protocol: "" },
  destination: { ...text("*"), not: false },
  dstport: { ...text("*"), protocol: "" },
  nat_address: "Interface address",
  nat_address_cell: text("Interface address"),
  nat_port: "*",
  static_port: "NO",
  descr,
  ...extra,
});

const list = {
  mode: "hybrid",
  dirty: true,
  apply: null,
  rules: [
    rule(0, "Lab outbound from the group"),
    rule(1, "Lab outbound to the group"),
    rule(2, '<b>"q"&\'s</b>', {
      disabled: true,
      muted: true,
      category: "lab_cat",
      nat_address: "198.51.100.0/24",
      nat_address_cell: text("198.51.100.0/24"),
      static_port: "YES",
    }),
    rule(3, "Lab v6 no nat", {
      nat_address: "<I>NO NAT</I>",
      nat_address_cell: text("<I>NO NAT</I>"),
    }),
  ],
  automatic: {
    sources: "LAN networks, Loopback networks, 127.0.0.0/8",
    uplinks: ["WAN"],
  },
};

const row = async (descr: string) => {
  const found = (await screen.findByText(descr)).closest("tr");
  if (!found) throw new Error(`no row for ${descr}`);
  return found;
};

beforeEach(() => window.history.replaceState({}, "", "/firewall_nat_out.php"));

test("the outbound list switches mode, acts on the selected rules and applies", async () => {
  const sent = stubFetch(({ url, method }) => {
    if (method === "GET" && url.startsWith(LIST))
      return new Response(JSON.stringify(list), { status: 200 });
    if (method === "GET")
      return new Response(JSON.stringify({ rows: [] }), { status: 200 });
    return new Response(
      JSON.stringify({ result: "saved", location: "/firewall_nat_out.php" }),
      { status: 200 },
    );
  });
  render(<FirewallNatOut />);
  // The stored text as text; NO NAT as the stock page's italics.
  expect(await screen.findByText('<b>"q"&\'s</b>')).toBeInTheDocument();
  expect(screen.getByText("NO NAT").tagName).toBe("I");
  // Each uplink has the ISAKMP rule and the general one.
  expect(
    screen.getAllByText("LAN networks, Loopback networks, 127.0.0.0/8"),
  ).toHaveLength(2);
  expect(screen.getByText("Auto created rule for ISAKMP")).toBeInTheDocument();
  // The mode, as the stock form posts it.
  await userEvent.click(
    screen.getByRole("radio", { name: /Manual outbound NAT rule generation/ }),
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posts(sent, LIST)).toHaveLength(1));
  expect(posts(sent, LIST)[0]).toEqual(posted("mode_advanced"));
  // Enable the selected rules.
  await userEvent.click(
    within(await row("Lab v6 no nat")).getByRole("checkbox", {
      name: "Select",
    }),
  );
  await userEvent.click(
    within(await row('<b>"q"&\'s</b>')).getByRole("checkbox", {
      name: "Select",
    }),
  );
  await userEvent.click(
    screen.getByRole("button", { name: "Enable selected" }),
  );
  await waitFor(() => expect(posts(sent, LIST)).toHaveLength(2));
  expect(posts(sent, LIST)[1]).toMatchObject({
    act: "toggle_enable",
    rule: ["3", "2"],
  });
  expect(posted("enable_selected").act).toBe("toggle_enable");
  // Apply, as the apply box's form posts it.
  await userEvent.click(screen.getByRole("button", { name: "Apply changes" }));
  await waitFor(() => expect(posts(sent, LIST)).toHaveLength(3));
  expect(posts(sent, LIST)[2]).toEqual(posted("apply"));
});

const choices = {
  interfaces: [["lan", "LAN"]],
  protocols: ["any", "TCP", "UDP", "TCP/UDP", "ICMP"],
  network_aliases: ["lab_hosts", "lab_nets"],
  networks: [
    ["any", "any"],
    ["(self)", "This Firewall"],
    ["lan", "LAN net"],
    ["lanip", "LAN address"],
  ],
  port_aliases: ["lab_ports"],
  wkports: [
    ["80", "HTTP (80)"],
    ["443", "HTTPS (443)"],
  ],
  targets: [
    ["lanip", "LAN address"],
    ["lab_hosts", "lab_hosts"],
  ],
  categories: ["lab_cat"],
};

const blank = {
  source: "any",
  source_subnet: 24,
  destination: "any",
  destination_subnet: 24,
  interface: "wan",
  protocol: null,
  sourceport: null,
  dstport: null,
  natport: null,
  target: null,
  targetip: null,
  targetip_subnet: null,
  poolopts: null,
  poolopts_sourcehashkey: null,
  descr: null,
  nonat: null,
  tag: null,
  tagged: null,
  disabled: null,
  staticnatport: null,
  nosync: null,
  ipprotocol: "inet",
  category: [],
};

test("the outbound editor posts what the stock form posts and shows PHP's errors", async () => {
  window.history.replaceState({}, "", "/firewall_nat_out_edit.php");
  const errors = stock("bad_ports").input_errors;
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(
          JSON.stringify({
            id: null,
            after: null,
            pconfig: blank,
            created: null,
            updated: null,
            choices,
          }),
          { status: 200 },
        )
      : new Response(
          JSON.stringify({ result: "failed", input_errors: errors }),
          { status: 200 },
        ),
  );
  render(<FirewallNatOutEdit />);
  await userEvent.selectOptions(
    await screen.findByRole("combobox", { name: "Interface" }),
    "lan",
  );
  await userEvent.selectOptions(
    screen.getByRole("combobox", { name: "Protocol" }),
    "tcp",
  );
  await userEvent.selectOptions(
    screen.getByRole("combobox", { name: "Source" }),
    "Single host or Network",
  );
  // The address field holds the page's value (any) until it is typed over.
  const address = screen.getByRole("textbox", { name: "Source address" });
  await userEvent.clear(address);
  await userEvent.type(address, "192.0.2.0");
  await userEvent.selectOptions(
    screen.getByRole("combobox", { name: "Source port" }),
    "(other)",
  );
  await userEvent.type(
    screen.getByRole("textbox", { name: "Source port" }),
    "80;ls",
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  for (const error of errors)
    expect(await screen.findByText(error)).toBeInTheDocument();
  const body = posts(sent, EDIT)[0] ?? {};
  const stockBody = posted("bad_ports");
  for (const key of [
    "interface",
    "protocol",
    "source",
    "sourceport",
    "destination",
    "ipprotocol",
    "Submit",
  ])
    expect(body[key], key).toEqual(stockBody[key]);
  // The hook's mask for the IPv4 source, as a browser would post it.
  expect(body.source_subnet).toBe("24");
});

test("a new category can be typed in, as the stock token field allows", async () => {
  window.history.replaceState({}, "", "/firewall_nat_out_edit.php?id=0");
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(
          JSON.stringify({
            id: 0,
            after: null,
            pconfig: {
              ...blank,
              interface: "lan",
              protocol: "any",
              source: "lab_group",
              descr: "Lab outbound from the group",
              category: ["lab_cat"],
            },
            created: { time: "11/14/23 22:13:20", username: "root@192.0.2.1" },
            updated: null,
            choices,
          }),
          { status: 200 },
        )
      : new Response(
          JSON.stringify({
            result: "saved",
            location: "/firewall_nat_out.php",
          }),
          { status: 200 },
        ),
  );
  render(<FirewallNatOutEdit />);
  expect(
    await screen.findByText("11/14/23 22:13:20 (root@192.0.2.1)"),
  ).toBeInTheDocument();
  // A text box with suggestions (the known categories) is a combobox.
  const category = screen.getByRole("combobox", { name: "Category" });
  await userEvent.type(category, "lab_new_cat{Enter}");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posts(sent, EDIT)).toHaveLength(1));
  expect(posts(sent, EDIT)[0]).toMatchObject({
    id: "0",
    category: ["lab_cat", "lab_new_cat"],
  });
  expect(posted("add_categories").category).toEqual(["lab_cat", "lab_new_cat"]);
});

test("an any-protocol rule saves untouched with protocol any, as the browser posts it", async () => {
  // The stock page stores no <protocol> for any, so the GET has none; its select shows its
  // first option (any), which the browser posts.
  window.history.replaceState({}, "", "/firewall_nat_out_edit.php?id=0");
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(
          JSON.stringify({
            id: 0,
            after: null,
            pconfig: {
              ...blank,
              interface: "lan",
              source: "lab_group",
              ipprotocol: "inet",
            },
            created: null,
            updated: null,
            choices,
          }),
          { status: 200 },
        )
      : new Response(
          JSON.stringify({
            result: "saved",
            location: "/firewall_nat_out.php",
          }),
          { status: 200 },
        ),
  );
  render(<FirewallNatOutEdit />);
  await userEvent.click(await screen.findByRole("button", { name: "Save" }));
  await waitFor(() => expect(posts(sent, EDIT)).toHaveLength(1));
  expect(posts(sent, EDIT)[0]?.protocol).toBe(
    Object.fromEntries(stock("edit_unchanged").posted).protocol,
  );
});
