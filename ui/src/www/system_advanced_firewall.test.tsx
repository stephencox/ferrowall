import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { mediaStyle } from "../test/phone";
import { stubFetch, type Sent } from "../test/recorded";
import { SystemAdvancedFirewall } from "./system_advanced_firewall";

const PAGE = "/ferrowall/www/system_advanced_firewall.php";

interface Case {
  posted: [string, string][];
  savemsg: string | null;
}

const recorded = import.meta.glob<Case>(
  "../../../crates/ferrowall-api/testdata/legacy/advanced_firewall_*.json",
  { eager: true, import: "default" },
);

function stock(name: string): Case {
  const found =
    recorded[
      `../../../crates/ferrowall-api/testdata/legacy/advanced_firewall_${name}.json`
    ];
  if (!found) throw new Error(`no recording advanced_firewall_${name}`);
  return found;
}

const posts = (sent: Sent[]) =>
  sent
    .filter((request) => request.method === "POST" && request.url === PAGE)
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

/** The lab's settings, as the page's GET gives them. */
const pconfig = {
  disablefilter: false,
  optimization: "normal",
  "state-policy": false,
  maximumstates: null,
  maximumfrags: null,
  adaptivestart: null,
  adaptiveend: null,
  noantilockout: false,
  aliasesresolveinterval: null,
  checkaliasesurlcert: false,
  maximumtableentries: null,
  disablereplyto: false,
  bogonsinterval: null,
  schedule_states: false,
  skip_rules_gw_down: false,
  lb_use_sticky: true,
  pf_share_forward: true,
  pf_disable_force_gw: false,
  srctrack: null,
  natreflection: false,
  enablebinatreflection: false,
  enablenatreflectionhelper: null,
  bypassstaticroutes: false,
  syncookies: null,
  syncookies_adaptstart: null,
  syncookies_adaptend: null,
  keepcounters: false,
  pfdebug: "urgent",
  no_ipv6_rfc4890_req: false,
  no_port0_block: false,
  no_sshlockout: false,
  no_virusprot: false,
  logdefaultblock: true,
  logdefaultpass: true,
  logoutboundnat: false,
  logbogons: true,
  logprivatenets: true,
};

const page = {
  pconfig,
  default_state_size: 404700,
  default_table_entries: 6070500,
  lockout_interface: "LAN",
};

beforeEach(() =>
  window.history.replaceState({}, "", "/system_advanced_firewall.php"),
);

test("the advanced firewall page posts what the stock form posts and shows its message", async () => {
  const savemsg = stock("unchanged").savemsg;
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(JSON.stringify(page), { status: 200 })
      : new Response(
          JSON.stringify({ result: "saved", savemsg, failed_steps: [] }),
          { status: 200 },
        ),
  );
  render(<SystemAdvancedFirewall />);
  expect(
    await screen.findByText(/On your system the default size is: 404700/),
  ).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posts(sent)).toHaveLength(1));
  // The same fields as the stock form posted over the same settings.
  expect(posts(sent)[0]).toEqual(Object.fromEntries(stock("unchanged").posted));
  expect(await screen.findByText(savemsg ?? "")).toBeInTheDocument();
});

test("the boxes post the stock form's values", async () => {
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(JSON.stringify(page), { status: 200 })
      : new Response(JSON.stringify({ result: "saved", savemsg: "" }), {
          status: 200,
        }),
  );
  render(<SystemAdvancedFirewall />);
  await userEvent.click(
    await screen.findByRole("checkbox", { name: "Keep counters" }),
  );
  await userEvent.click(
    screen.getByRole("checkbox", { name: "Disable port 0 block" }),
  );
  await userEvent.click(
    screen.getByRole("checkbox", {
      name: "Bypass firewall rules for traffic on the same interface",
    }),
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posts(sent)).toHaveLength(1));
  expect(posts(sent)[0]).toMatchObject({
    keepcounters: "on",
    no_port0_block: "1",
    bypassstaticroutes: "yes",
  });
});

test("a setting in the address is pointed at, as the stock page does", async () => {
  window.history.replaceState(
    {},
    "",
    "/system_advanced_firewall.php#bypassstaticroutes",
  );
  stubFetch(() => new Response(JSON.stringify(page), { status: 200 }));
  render(<SystemAdvancedFirewall />);
  const arrow = await screen.findByTestId("highlighted");
  expect(arrow.closest("tr")?.textContent).toMatch(/Static route filtering/);
});

test("an address naming no setting leaves the syncookie values shown, as the stock script stops", async () => {
  // The rule lookup's #search=<rid>: window_highlight_table_option() throws on it, and the
  // stock page's script never hides the adaptive values.
  window.history.replaceState(
    {},
    "",
    "/system_advanced_firewall.php#search=60533d555322b9f6a009f71c1c471480",
  );
  stubFetch(() => new Response(JSON.stringify(page), { status: 200 }));
  render(<SystemAdvancedFirewall />);
  expect(await screen.findByText("Statetable usage")).toBeInTheDocument();
  expect(screen.queryByTestId("highlighted")).not.toBeInTheDocument();
});

test("a setting's row stacks its label above its field below md", async () => {
  stubFetch(() => new Response(JSON.stringify(page), { status: 200 }));
  const { container } = render(<SystemAdvancedFirewall />);
  await screen.findByRole("checkbox", { name: "Keep counters" });
  const setting = container.querySelector("tr[data-setting='keepcounters']");
  const [label, control] = [...(setting?.querySelectorAll("td") ?? [])];
  expect(mediaStyle(setting, "(min-width:0px)")).toContain("display: block");
  expect(mediaStyle(setting, "(min-width:900px)")).toContain(
    "display: table-row",
  );
  expect(mediaStyle(label ?? null, "(min-width:0px)")).toContain(
    "display: block",
  );
  expect(mediaStyle(label ?? null, "(min-width:900px)")).toContain(
    "width: 22%",
  );
  expect(mediaStyle(control ?? null, "(min-width:0px)")).toContain(
    "display: block",
  );
});
