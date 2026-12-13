import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { cardsOf, grids, phone } from "../test/phone";
import { stubFetch, type Sent } from "../test/recorded";
import { FirewallScrub, FirewallScrubEdit } from "./firewall_scrub";

const LIST = "/ferrowall/www/firewall_scrub.php";
const EDIT = "/ferrowall/www/firewall_scrub_edit.php";

interface Case {
  posted: [string, string][];
  location: string | null;
  input_errors: string[];
}

const recorded = import.meta.glob<Case>(
  "../../../crates/ferrowall-api/testdata/legacy/scrub_*.json",
  { eager: true, import: "default" },
);

function stock(name: string): Case {
  const found =
    recorded[
      `../../../crates/ferrowall-api/testdata/legacy/scrub_${name}.json`
    ];
  if (!found) throw new Error(`no recording scrub_${name}`);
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

const cell = (value: string, kind = "address", extra = {}) => ({
  not: false,
  value,
  kind,
  ...extra,
});

const list = {
  scrubnodf: false,
  scrubrnid: false,
  scrub_interface_disable: false,
  savemsg: null,
  dirty: true,
  apply: null,
  rules: [
    {
      id: 0,
      disabled: false,
      interfaces: "LAN",
      src: cell("", "address"),
      dst: cell(""),
      descr: "Lab scrub",
    },
    {
      id: 1,
      disabled: true,
      interfaces: "LAN, lab_group",
      src: cell("lab_hosts", "alias", {
        title: "<strong>Lab hosts</strong><br/>192.0.2.10",
      }),
      dst: cell("lanip", "net", { label: "LAN address" }),
      descr: '<b>"q"&\'s</b>',
    },
    {
      id: 2,
      disabled: false,
      interfaces: "Loopback",
      src: { ...cell("192.0.2.0"), not: true },
      dst: cell("any", "net", { label: "any" }),
      descr: "lab_scrub2",
    },
  ],
};

const posts = (sent: Sent[], url: string) =>
  sent
    .filter((request) => request.method === "POST" && request.url === url)
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

const serve = () =>
  stubFetch(({ method }) =>
    method === "GET"
      ? new Response(JSON.stringify(list), { status: 200 })
      : new Response(
          JSON.stringify({ result: "saved", location: "/firewall_scrub.php" }),
        ),
  );

const cardOf = (text: string) => {
  const found = grids()
    .flatMap((grid) => cardsOf(grid))
    .find((card) => card.textContent?.includes(text));
  if (!found) throw new Error(`no card for ${text}`);
  return found;
};

const row = async (text: string) => {
  const found = (await screen.findByText(text)).closest("tr");
  if (!found) throw new Error(`no row for ${text}`);
  return found;
};

beforeEach(() => window.history.replaceState({}, "", "/firewall_scrub.php"));

test("the scrub list moves, toggles and applies as the stock page posts", async () => {
  const sent = stubFetch(({ method, body }) => {
    if (method === "GET")
      return new Response(JSON.stringify(list), { status: 200 });
    const asked = JSON.parse(body ?? "{}") as Record<string, unknown>;
    const location = asked.apply
      ? "/firewall_scrub.php?savemsg=yes"
      : "/firewall_scrub.php";
    return new Response(JSON.stringify({ result: "saved", location }), {
      status: 200,
    });
  });
  render(<FirewallScrub />);
  // The stored text is shown as text, as the stock page shows it escaped.
  const hostile = await screen.findByText('<b>"q"&\'s</b>');
  expect(screen.getByText("LAN address")).toBeInTheDocument();
  expect(
    screen.getByText(/The firewall rule configuration has been changed/),
  ).toBeInTheDocument();
  // Select the third rule and move it before the first.
  await userEvent.click(
    within(await row("lab_scrub2")).getByRole("checkbox", { name: "Select" }),
  );
  await userEvent.click(
    within(await row("Lab scrub")).getByRole("button", {
      name: "Move selected rules before this rule",
    }),
  );
  await waitFor(() => expect(posts(sent, LIST)).toHaveLength(1));
  const moved = posts(sent, LIST)[0];
  const stockMove = posted("move_before");
  expect({ act: moved?.act, id: moved?.id, rule: moved?.rule }).toEqual(
    stockMove,
  );
  // The disabled rule's toggle enables it.
  await userEvent.click(
    within(hostile.closest("tr") as HTMLElement).getByRole("button", {
      name: "Enable",
    }),
  );
  await waitFor(() => expect(posts(sent, LIST)).toHaveLength(2));
  const toggled = posts(sent, LIST)[1];
  expect({ act: toggled?.act, id: toggled?.id }).toEqual(posted("toggle_on"));
  // Apply, as the apply box's own form posts it.
  await userEvent.click(screen.getByRole("button", { name: "Apply changes" }));
  await waitFor(() => expect(posts(sent, LIST)).toHaveLength(3));
  expect(posts(sent, LIST)[2]).toEqual(posted("apply"));
  await waitFor(() => expect(window.location.search).toBe("?savemsg=yes"));
});

test("deleting the selected rules asks first", async () => {
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(JSON.stringify(list), { status: 200 })
      : new Response(
          JSON.stringify({ result: "saved", location: "/firewall_scrub.php" }),
          {
            status: 200,
          },
        ),
  );
  render(<FirewallScrub />);
  await screen.findByText("Lab scrub");
  await userEvent.click(
    within(await row("Lab scrub")).getByRole("checkbox", { name: "Select" }),
  );
  await userEvent.click(
    within(await row("lab_scrub2")).getByRole("checkbox", { name: "Select" }),
  );
  await userEvent.click(
    screen.getByRole("button", { name: "delete selected rules" }),
  );
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getByText(
      "Do you really want to delete the selected rules?",
    ),
  ).toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("button", { name: "Yes" }));
  await waitFor(() => expect(posts(sent, LIST)).toHaveLength(1));
  expect(posts(sent, LIST)[0]).toEqual({
    ...posted("delete_selected"),
    id: "",
  });
});

const choices = {
  // As the API lists them: by description, in natural order.
  interfaces: [
    ["lan", "LAN"],
    ["lo0", "Loopback"],
    ["lab_group", "lab_group"],
  ],
  protocols: ["any", "TCP", "UDP", "TCP/UDP", "ICMP"],
  network_aliases: ["lab_hosts", "lab_nets"],
  port_aliases: ["lab_ports"],
  networks: [["any", "any"]],
  wkports: [
    ["80", "HTTP (80)"],
    ["443", "HTTPS (443)"],
  ],
  tos: [
    ["", "Do not change"],
    ["lowdelay", "lowdelay"],
  ],
};

const blank = Object.fromEntries(
  [
    "interface",
    "proto",
    "srcnot",
    "src",
    "srcmask",
    "dstnot",
    "dst",
    "dstmask",
    "dstport",
    "no-df",
    "random-id",
    "max-mss",
    "min-ttl",
    "set-tos",
    "descr",
    "disabled",
    "direction",
    "srcport",
    "noscrub",
  ].map((name) => [name, null]),
);

test("the scrub editor posts what the stock form posts and shows PHP's input errors", async () => {
  window.history.replaceState({}, "", "/firewall_scrub_edit.php");
  const errors = stock("bad_ports").input_errors;
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(
          JSON.stringify({
            id: null,
            after: null,
            pconfig: { ...blank, src: "any", dst: "any", direction: "in" },
            created: null,
            updated: null,
            choices,
          }),
          { status: 200 },
        )
      : new Response(
          JSON.stringify({ result: "failed", input_errors: errors }),
          {
            status: 200,
          },
        ),
  );
  render(<FirewallScrubEdit />);
  const interfaces = await screen.findByRole("listbox", { name: "Interface" });
  await userEvent.selectOptions(interfaces, "lan");
  await userEvent.selectOptions(
    screen.getByRole("combobox", { name: "Protocol" }),
    "tcp",
  );
  // The destination port typed in as "other", the source port behind Advanced.
  const destination = screen.getByRole("combobox", {
    name: "Destination port",
  });
  await userEvent.selectOptions(destination, "(other)");
  await userEvent.type(
    screen.getByRole("textbox", { name: "Destination port" }),
    "80;ls",
  );
  await userEvent.click(screen.getByRole("button", { name: "Advanced" }));
  await userEvent.selectOptions(
    screen.getByRole("combobox", { name: "Source port" }),
    "(other)",
  );
  await userEvent.type(
    screen.getByRole("textbox", { name: "Source port" }),
    "$(id)",
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  for (const error of errors)
    expect(await screen.findByText(error)).toBeInTheDocument();
  const body = posts(sent, EDIT)[0] ?? {};
  const stockBody = posted("bad_ports");
  for (const key of [
    "interface",
    "proto",
    "dstport",
    "srcport",
    "src",
    "dst",
    "direction",
    "id",
    "after",
    "Submit",
  ])
    expect(body[key], key).toEqual(stockBody[key]);
});

test("a no-scrub rule posts no normalizations, as the stock form disables them", async () => {
  window.history.replaceState({}, "", "/firewall_scrub_edit.php");
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(
          JSON.stringify({
            id: null,
            after: null,
            pconfig: { ...blank, src: "any", dst: "any", direction: "in" },
            created: null,
            updated: null,
            choices,
          }),
          { status: 200 },
        )
      : new Response(
          JSON.stringify({ result: "saved", location: "/firewall_scrub.php" }),
          {
            status: 200,
          },
        ),
  );
  render(<FirewallScrubEdit />);
  const interfaces = await screen.findByRole("listbox", { name: "Interface" });
  await userEvent.selectOptions(interfaces, "lo0");
  await userEvent.click(
    screen.getByRole("checkbox", { name: "No scrub (NOT)" }),
  );
  expect(
    screen.queryByRole("textbox", { name: "Max mss" }),
  ).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posts(sent, EDIT)).toHaveLength(1));
  const body = posts(sent, EDIT)[0] ?? {};
  const stockBody = posted("add_noscrub");
  expect(body.noscrub).toEqual(stockBody.noscrub);
  // (The recorder posts the form's fields as the HTML holds them, before its script
  // disables these; a browser leaves them out.)
  for (const key of ["max-mss", "set-tos", "min-ttl"])
    expect(key in body, key).toBe(false);
  await waitFor(() =>
    expect(window.location.pathname).toBe("/firewall_scrub.php"),
  );
});

test("the masks follow the stock hook_ipv4v6", async () => {
  window.history.replaceState({}, "", "/firewall_scrub_edit.php?id=1");
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(
          JSON.stringify({
            id: 1,
            after: null,
            // As ?id=1: an alias source and an interface address as the destination, no
            // masks stored.
            pconfig: {
              ...blank,
              interface: "lan,lab_group",
              src: "lab_hosts",
              dst: "lanip",
              direction: "out",
            },
            created: null,
            updated: null,
            choices,
          }),
          { status: 200 },
        )
      : new Response(
          JSON.stringify({ result: "saved", location: "/firewall_scrub.php" }),
          { status: 200 },
        ),
  );
  render(<FirewallScrubEdit />);
  // The stock selectpicker's text for the chosen interfaces.
  expect(await screen.findByText("LAN , lab_group")).toBeInTheDocument();
  // lanip isn't one of the destination's choices: it is a single host, its mask hooked to
  // 24 from the select's first option, with masks up to 32 only.
  const mask = screen.getAllByRole("combobox", {
    name: "/",
  })[0] as HTMLSelectElement;
  expect(mask).toHaveValue("24");
  expect(within(mask).getAllByRole("option")).toHaveLength(32);
  // An IPv6 address changes it to 64 and offers every length; back to IPv4, 32.
  const address = screen.getByRole("textbox", { name: "Destination address" });
  await userEvent.clear(address);
  await userEvent.type(address, "2001:db8::1");
  expect(mask).toHaveValue("64");
  expect(within(mask).getAllByRole("option")).toHaveLength(128);
  await userEvent.clear(address);
  await userEvent.type(address, "192.0.2.1");
  expect(mask).toHaveValue("32");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posts(sent, EDIT)).toHaveLength(1));
  const body = posts(sent, EDIT)[0] ?? {};
  expect(body.dstmask).toBe("32");
  // The alias source's hidden mask is posted as the hook left it.
  expect(body.srcmask).toBe("24");
});

test("a new scrub rule saves its protocol as the select shows it", async () => {
  window.history.replaceState({}, "", "/firewall_scrub_edit.php");
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(
          JSON.stringify({
            id: null,
            after: null,
            pconfig: { ...blank, src: "any", dst: "any", direction: "in" },
            created: null,
            updated: null,
            choices,
          }),
          { status: 200 },
        )
      : new Response(
          JSON.stringify({ result: "saved", location: "/firewall_scrub.php" }),
          { status: 200 },
        ),
  );
  render(<FirewallScrubEdit />);
  await userEvent.selectOptions(
    await screen.findByRole("listbox", { name: "Interface" }),
    "lan",
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posts(sent, EDIT)).toHaveLength(1));
  expect(posts(sent, EDIT)[0]?.proto).toBe(
    Object.fromEntries(stock("add_after_unknown").posted).proto,
  );
});

test("on a phone the rules are cards, the bulk buttons and Add above them", async () => {
  phone();
  serve();
  render(<FirewallScrub />);
  await screen.findByText(/Lab scrub/);
  expect(grids()[0]?.querySelector("table")).toBeNull();
  expect(cardsOf(grids()[0])).toHaveLength(3);
  expect(screen.getByText("Detailed settings")).toBeVisible();
  expect(screen.getByRole("link", { name: "Add" })).toHaveAttribute(
    "href",
    "/firewall_scrub_edit.php",
  );
  expect(
    screen.getByRole("button", { name: "Move selected rules to end" }),
  ).toBeVisible();
  // The footer's alias legend stays under the cards.
  expect(grids()[0]).toHaveTextContent("Alias (click to view/edit)");
  // A bare source says what it is.
  expect(cardOf("lab_scrub2")).toHaveTextContent("Source:");
});

test("on a phone a card shows whether its rule is enabled", async () => {
  phone();
  serve();
  render(<FirewallScrub />);
  await screen.findByText(/Lab scrub/);
  const on = within(cardOf("Lab scrub")).getByTestId("PlayArrowIcon");
  const off = within(cardOf("lab_hosts")).getByTestId("PlayArrowIcon");
  expect(on.getAttribute("class")).toContain("colorSuccess");
  expect(off.getAttribute("class")).toContain("colorDisabled");
  // The desktop button's own label: what a tap would do.
  expect(within(cardOf("Lab scrub")).getByTitle("Disable").closest("svg")).toBe(
    on,
  );
  expect(within(cardOf("lab_hosts")).getByTitle("Enable").closest("svg")).toBe(
    off,
  );
});

test("on a phone two selected cards are deleted together, after the question", async () => {
  phone();
  const sent = serve();
  render(<FirewallScrub />);
  await screen.findByText(/Lab scrub/);
  await userEvent.click(
    within(cardOf("Lab scrub")).getByRole("checkbox", { name: "Select" }),
  );
  await userEvent.click(
    within(cardOf("lab_scrub2")).getByRole("checkbox", { name: "Select" }),
  );
  await userEvent.click(
    screen.getByRole("button", { name: "delete selected rules" }),
  );
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getByText(
      "Do you really want to delete the selected rules?",
    ),
  ).toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("button", { name: "Yes" }));
  await waitFor(() => expect(posts(sent, LIST)).toHaveLength(1));
  expect(posts(sent, LIST)[0]).toEqual({
    ...posted("delete_selected"),
    id: "",
  });
  expect(posts(sent, LIST)[0]?.rule).toEqual(["0", "2"]);
});

test("on a phone Select all picks every card, and a card's tap edits", async () => {
  phone();
  const sent = serve();
  render(<FirewallScrub />);
  await screen.findByText(/Lab scrub/);
  await userEvent.click(screen.getByRole("checkbox", { name: "Select all" }));
  for (const card of cardsOf(grids()[0]))
    expect(
      within(card).getByRole("checkbox", { name: "Select" }),
    ).toBeChecked();
  await userEvent.click(
    screen.getByRole("button", { name: "Move selected rules to end" }),
  );
  await waitFor(() => expect(posts(sent, LIST)).toHaveLength(1));
  expect(posts(sent, LIST)[0]).toMatchObject({
    act: "move",
    id: "3",
    rule: ["0", "1", "2"],
  });
  await userEvent.click(screen.getByText(/Lab scrub/));
  expect(window.location.pathname + window.location.search).toBe(
    "/firewall_scrub_edit.php?id=0",
  );
});

test("on a phone a card's Actions are the desktop's row buttons", async () => {
  phone();
  const sent = serve();
  render(<FirewallScrub />);
  await screen.findByText(/Lab scrub/);
  await userEvent.click(
    within(cardOf("lab_scrub2")).getByRole("checkbox", { name: "Select" }),
  );
  await userEvent.click(
    within(cardOf("Lab scrub")).getByRole("button", { name: "Actions" }),
  );
  expect(
    screen.getAllByRole("menuitem").map((item) => item.textContent),
  ).toEqual([
    "Disable",
    "Move selected rules before this rule",
    "Edit",
    "Delete",
    "Clone",
  ]);
  await userEvent.click(
    screen.getByRole("menuitem", {
      name: "Move selected rules before this rule",
    }),
  );
  await waitFor(() => expect(posts(sent, LIST)).toHaveLength(1));
  expect(posts(sent, LIST)[0]).toMatchObject({
    act: "move",
    id: "0",
    rule: ["2"],
  });
  await userEvent.click(
    within(cardOf("Lab scrub")).getByRole("button", { name: "Actions" }),
  );
  await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getByText("Do you really want to delete this rule?"),
  ).toBeInTheDocument();
});
