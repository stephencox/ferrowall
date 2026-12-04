import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { NatRules, type Entry } from "./nat_rule";

const FORMS: Record<Entry, string> = {
  source_nat: "dialogSNatRule",
  d_nat: "dialogDNatRule",
  one_to_one: "dialogOneToOneRule",
  npt: "dialogNptRule",
};

/** Each page's recorded search with two or more rules, and their descriptions. */
const SEARCHES: Record<Entry, [string, string, string]> = {
  source_nat: ["firewall_snat_search_rules", "rec_snat edited", "lab_snat"],
  d_nat: ["firewall_dnat_search_moved", "rec_rdr created", "Lab port forward"],
  one_to_one: [
    "firewall_nat_one_to_one_search_moved",
    "rec_binat edited",
    "rec_third",
  ],
  npt: ["firewall_nat_npt_search_moved", "rec_npt edited", "rec_third"],
};

/** A recorded answer, each masked uuid given a distinct one in order. */
function answer(name: string) {
  let n = 0;
  const body = recording(name).body.replace(/<uuid>/g, () => {
    n += 1;
    return `00000000-0000-4000-8000-${String(n).padStart(12, "0")}`;
  });
  return new Response(body, { status: 200 });
}

function serve(entry: Entry, mode = "hybrid") {
  let snatMode = mode;
  return stubFetch(({ url, method, body }) => {
    const path = url.replace(/\/$/, "").split("?")[0] ?? "";
    for (const form of [FORMS[entry], "dialogSNatMode"]) {
      if (path === `/ferrowall/forms/OPNsense/Firewall/${form}`)
        return new Response(
          JSON.stringify(recordedForm(`OPNsense/Firewall/${form}`)),
          { status: 200 },
        );
      if (path.startsWith(`/ferrowall/forms/OPNsense/Firewall/${form}/grid`))
        return new Response(
          JSON.stringify(recordedForm(`OPNsense/Firewall/${form}`, "grid")),
          { status: 200 },
        );
    }
    const api = `/api/firewall/${entry}/`;
    if (path === `${api}search_rule` && method === "POST") {
      if (entry === "source_nat" && snatMode === "advanced")
        return answer("firewall_snat_search_advanced");
      return answer(SEARCHES[entry][0]);
    }
    if (path === `${api}list_categories`)
      return answer("firewall_nat_one_to_one_list_categories_used");
    if (path === `${api}list_network_select_options`)
      return answer("firewall_nat_network_options");
    if (path === `${api}list_port_select_options`)
      return answer("firewall_nat_port_options");
    if (path === "/api/firewall/source_nat/get")
      return answer("firewall_snat_get");
    if (path === "/api/firewall/source_nat/set" && method === "POST") {
      const posted = JSON.parse(body ?? "{}") as {
        filter?: { general?: { snat_mode?: string } };
      };
      snatMode = posted.filter?.general?.snat_mode ?? snatMode;
      return new Response(JSON.stringify({ result: "saved" }), { status: 200 });
    }
    if (path === `${api}apply` && method === "POST")
      return new Response(JSON.stringify({ status: "OK\n\n" }), {
        status: 200,
      });
    if (path.startsWith(`${api}move_rule_before/`) && method === "POST")
      return new Response(JSON.stringify({ status: "ok" }), { status: 200 });
    if (path.startsWith(`${api}toggle_rule_log/`) && method === "POST")
      return new Response(JSON.stringify({ status: "ok" }), { status: 200 });
    if (path.startsWith(`${api}get_rule/`))
      return answer(
        {
          source_nat: "firewall_snat_get_rule",
          d_nat: "firewall_dnat_get_rule",
          one_to_one: "firewall_nat_one_to_one_get",
          npt: "firewall_nat_npt_get",
        }[entry],
      );
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[], start: string) =>
  sent.filter(
    (request) => request.url.startsWith(start) && request.method === "POST",
  );

const row = async (text: string) => {
  const cell = await screen.findByText(text);
  const found = cell.closest("tr");
  if (!found) throw new Error(`no row for ${text}`);
  return found;
};

beforeEach(() => window.localStorage.clear());

test.each(["source_nat", "d_nat", "one_to_one", "npt"] as Entry[])(
  "each NAT page lists, edits, moves and applies (%s)",
  async (entry) => {
    window.history.replaceState({}, "", `/ui/firewall/${entry}`);
    const sent = serve(entry);
    render(<NatRules entrypoint={entry} />);
    const [, first, second] = SEARCHES[entry];
    const moved = await row(first);
    const target = await row(second);
    // The pickers' options are loaded when the page opens, as the stock page loads them.
    await waitFor(() =>
      expect(
        sent.some((request) =>
          request.url.includes("list_network_select_options"),
        ),
      ).toBe(true),
    );
    // Move: the one selected rule before the one whose button is pressed.
    await userEvent.click(
      within(moved).getByRole("checkbox", { name: "Select" }),
    );
    await userEvent.click(
      within(target).getByRole("button", {
        name: "Move 1 rule(s) before this rule in selection order",
      }),
    );
    await waitFor(() =>
      expect(
        posted(sent, `/api/firewall/${entry}/move_rule_before/`),
      ).toHaveLength(1),
    );
    // Edit opens the rule's dialog.
    await userEvent.click(
      within(await row(second)).getByRole("button", { name: "Edit" }),
    );
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    // Apply.
    await userEvent.click(screen.getByRole("button", { name: "Apply" }));
    await waitFor(() =>
      expect(posted(sent, `/api/firewall/${entry}/apply`)).toHaveLength(1),
    );
  },
);

test("a move asks for at least one selected rule", async () => {
  window.history.replaceState({}, "", "/ui/firewall/one_to_one");
  const sent = serve("one_to_one");
  render(<NatRules entrypoint="one_to_one" />);
  const target = await row("rec_third");
  await userEvent.click(
    within(target).getByRole("button", {
      name: "Select rules to move before this rule",
    }),
  );
  expect(
    await screen.findByText("Please select at least one rule to move."),
  ).toBeInTheDocument();
  expect(
    posted(sent, "/api/firewall/one_to_one/move_rule_before/"),
  ).toHaveLength(0);
});

test("the port forwards' automatic rules stay folded until opened", async () => {
  window.history.replaceState({}, "", "/ui/firewall/d_nat");
  serve("d_nat");
  render(<NatRules entrypoint="d_nat" />);
  await row("Lab port forward");
  // 26.7.10: configd's anti-lockout rules, described as filter.inc describes them.
  const lockout =
    "Anti-lockout; prevent redirects for protected ports to this interface address";
  expect(screen.queryByText(lockout)).not.toBeInTheDocument();
  await userEvent.click(
    screen.getByRole("button", { name: "Automatically generated rules" }),
  );
  expect(await screen.findAllByText(lockout)).toHaveLength(2);
});

test("the Source NAT mode changes what is listed", async () => {
  window.history.replaceState({}, "", "/ui/firewall/source_nat");
  const sent = serve("source_nat");
  render(<NatRules entrypoint="source_nat" />);
  await row("lab_snat");
  const searches = () =>
    posted(sent, "/api/firewall/source_nat/search_rule").length;
  const before = searches();
  const mode = await screen.findByRole("combobox", { name: "Mode" });
  expect(mode).toHaveValue("hybrid");
  await userEvent.selectOptions(mode, "advanced");
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  // Apply saves the mode first, then applies, then searches again.
  await waitFor(() =>
    expect(posted(sent, "/api/firewall/source_nat/apply")).toHaveLength(1),
  );
  const set = posted(sent, "/api/firewall/source_nat/set")[0];
  expect(JSON.parse(set?.body ?? "{}")).toEqual({
    filter: { general: { snat_mode: "advanced" } },
  });
  await waitFor(() => expect(searches()).toBeGreaterThan(before));
  expect(await screen.findByText("lab_snat")).toBeInTheDocument();
});

test("the Source NAT mode's full help shows its help", async () => {
  // 26.7.10's base_form draws "full help" over frm_dialogSNatMode (its field has help).
  window.history.replaceState({}, "", "/ui/firewall/source_nat");
  serve("source_nat");
  render(<NatRules entrypoint="source_nat" />);
  await row("lab_snat");
  const help = /Choose how source NAT rules are handled/;
  expect(screen.queryByText(help)).toBeNull();
  await userEvent.click(screen.getByRole("checkbox", { name: "full help" }));
  expect(screen.getByText(help)).toBeVisible();
});

test("a NAT page's #search= is searched for from the first search", async () => {
  window.history.replaceState(
    {},
    "",
    "/ui/firewall/one_to_one#search=rec_third",
  );
  const sent = serve("one_to_one");
  render(<NatRules entrypoint="one_to_one" />);
  await row("rec_third");
  const first = sent.find((request) =>
    request.url.startsWith("/api/firewall/one_to_one/search_rule"),
  );
  expect(JSON.parse(first?.body ?? "{}")).toHaveProperty(
    "searchPhrase",
    "rec_third",
  );
});
