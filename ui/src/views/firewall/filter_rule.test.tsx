import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { advancedIds, FirewallFilter } from "./filter_rule";

const API = "/api/firewall/filter/";

/** A recorded answer, each masked uuid given a distinct one in order. */
function answer(name: string) {
  let n = 0;
  const body = recording(name).body.replace(/<uuid>/g, () => {
    n += 1;
    return `00000000-0000-4000-8000-${String(n).padStart(12, "0")}`;
  });
  return new Response(body, { status: 200 });
}

interface Posted {
  interface?: string;
  show_all?: unknown;
  category?: string[];
}

function serve() {
  return stubFetch(({ url, method, body }) => {
    const path = url.replace(/\/$/, "").split("?")[0] ?? "";
    const form = "/ferrowall/forms/OPNsense/Firewall/dialogFilterRule";
    if (path === form)
      return new Response(
        JSON.stringify(recordedForm("OPNsense/Firewall/dialogFilterRule")),
        { status: 200 },
      );
    if (path.startsWith(`${form}/grid`))
      return new Response(
        JSON.stringify(
          recordedForm("OPNsense/Firewall/dialogFilterRule", "grid"),
        ),
        { status: 200 },
      );
    if (path === `${API}search_rule` && method === "POST") {
      const sent = JSON.parse(body ?? "{}") as Posted;
      if (sent.show_all) return answer("firewall_filter_search_inspect");
      if (sent.interface === "")
        return answer("firewall_filter_search_floating");
      if (sent.interface === "lan") return answer("firewall_filter_search_lan");
      return answer("firewall_filter_search_all");
    }
    if (path === `${API}get_interface_list`)
      return answer("firewall_filter_get_interface_list");
    if (path === `${API}list_categories`)
      return answer("firewall_filter_list_categories");
    if (path === `${API}list_network_select_options`)
      return answer("firewall_filter_list_network_options");
    if (path === `${API}list_port_select_options`)
      return answer("firewall_filter_list_port_options");
    if (path === `${API}get_rule`)
      return answer("firewall_filter_get_rule_new");
    if (path.startsWith(`${API}get_rule/`))
      return answer("firewall_filter_get_rule");
    if (path.startsWith(`${API}move_rule_before/`) && method === "POST")
      return new Response(JSON.stringify({ status: "ok" }), { status: 200 });
    if (path === `${API}apply` && method === "POST")
      return new Response(JSON.stringify({ status: "OK\n\n" }), {
        status: 200,
      });
    return new Response("", { status: 404 });
  });
}

const searches = (sent: Sent[]) =>
  sent
    .filter(
      (request) =>
        request.url.startsWith(`${API}search_rule`) &&
        request.method === "POST",
    )
    .map((request) => JSON.parse(request.body ?? "{}") as Posted);

const row = async (text: string) => {
  const cell = await screen.findByText(text);
  const found = cell.closest("tr");
  if (!found) throw new Error(`no row for ${text}`);
  return found;
};

beforeEach(() => {
  window.localStorage.clear();
  window.history.replaceState({}, "", "/ui/firewall/filter#interface=lan");
});

test("the rules page lists each interface tab", async () => {
  const sent = serve();
  render(<FirewallFilter />);
  await row("lab_pass");
  // The hash's interface is asked for from the first search on.
  expect(searches(sent)[0]?.interface).toBe("lan");
  const picker = await screen.findByRole("combobox", { name: "Interface" });
  await waitFor(() => expect(picker).toHaveValue("lan"));
  await userEvent.selectOptions(picker, "__floating");
  await waitFor(() => expect(searches(sent).at(-1)?.interface).toBe(""));
  expect(window.location.hash).toBe("#interface=__floating");
  await userEvent.selectOptions(picker, "__any");
  await waitFor(() =>
    expect(searches(sent).at(-1)).not.toHaveProperty("interface"),
  );
});

test("inspect shows the statistics columns", async () => {
  const sent = serve();
  render(<FirewallFilter />);
  await row("lab_pass");
  expect(
    screen.queryByRole("columnheader", { name: "Statistics" }),
  ).not.toBeInTheDocument();
  await userEvent.click(
    screen.getByRole("button", { name: "Show rule statistics" }),
  );
  await waitFor(() => expect(searches(sent).at(-1)?.show_all).toBe(true));
  expect(
    await screen.findByRole("columnheader", { name: "Statistics" }),
  ).toBeInTheDocument();
});

test("the selected rules are moved before the one clicked, in the order picked", async () => {
  const sent = serve();
  render(<FirewallFilter />);
  const shaped = await row("lab_shaped");
  const off = await row("lab_off");
  const target = await row("lab_pass");
  // Nothing selected: the button says so (26.7.10).
  expect(
    within(target).getByRole("button", {
      name: "Select rules to move before this rule",
    }),
  ).toBeVisible();
  await userEvent.click(
    within(shaped).getByRole("checkbox", { name: "Select" }),
  );
  await userEvent.click(within(off).getByRole("checkbox", { name: "Select" }));
  await userEvent.click(
    within(target).getByRole("button", {
      name: "Move 2 rule(s) before this rule in selection order",
    }),
  );
  await waitFor(() =>
    expect(
      sent.filter((request) =>
        request.url.startsWith(`${API}move_rule_before/`),
      ),
    ).toHaveLength(1),
  );
  const url =
    sent.find((request) => request.url.startsWith(`${API}move_rule_before/`))
      ?.url ?? "";
  const [moved] = url.slice(`${API}move_rule_before/`.length).split("/");
  expect(moved?.split(",")).toHaveLength(2);
  // Logging for the selection: one request for both.
  await userEvent.click(
    screen.getByRole("button", { name: "Enable logging for selected" }),
  );
  await waitFor(() =>
    expect(
      sent.filter(
        (request) =>
          request.url.startsWith(`${API}toggle_rule_log/${moved ?? ""}/1`) &&
          request.method === "POST",
      ),
    ).toHaveLength(1),
  );
});

test("a new rule takes the picked interface and categories", async () => {
  serve();
  render(<FirewallFilter />);
  await row("lab_pass");
  const categories = await screen.findByRole("listbox", { name: "Categories" });
  await waitFor(() =>
    expect(within(categories).getAllByRole("option")).not.toHaveLength(0),
  );
  await userEvent.selectOptions(categories, "lab_cat");
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  const dialog = await screen.findByRole("dialog");
  await waitFor(() =>
    expect(within(dialog).getByText("lab_cat")).toBeInTheDocument(),
  );
  expect(within(dialog).getAllByText("LAN").length).toBeGreaterThan(0);
});

test("the automatic rules stay folded until opened", async () => {
  serve();
  window.history.replaceState({}, "", "/ui/firewall/filter#interface=lan");
  render(<FirewallFilter />);
  await row("lab_pass");
  expect(
    screen.queryByText("Default deny / state violation rule"),
  ).not.toBeInTheDocument();
  await userEvent.click(
    screen.getAllByRole("button", {
      name: "Automatically generated rules",
    })[0] as HTMLElement,
  );
  expect(
    await screen.findByText("Default deny / state violation rule"),
  ).toBeInTheDocument();
});

test("the page's #search= is searched for from the first search", async () => {
  window.history.replaceState({}, "", "/ui/firewall/filter#search=lab_pass");
  const sent = serve();
  render(<FirewallFilter />);
  await row("lab_pass");
  const first = sent.find((request) =>
    request.url.startsWith(`${API}search_rule`),
  );
  expect(JSON.parse(first?.body ?? "{}")).toHaveProperty(
    "searchPhrase",
    "lab_pass",
  );
});

test("a rule's match mode and advanced options show without hovering", async () => {
  serve();
  render(<FirewallFilter />);
  const plain = await row("lab_pass");
  const shaped = await row("lab_shaped");
  // Stock colours them: warning when on, muted when off.
  const advanced = (rule: HTMLElement) =>
    within(rule).getByLabelText(/^Advanced mode/);
  expect(advanced(plain)).toHaveAccessibleName("Advanced mode disabled");
  expect(advanced(plain)).toHaveStyle({ color: "#999" });
  expect(advanced(shaped)).toHaveAccessibleName(/^Advanced mode enabled/);
  expect(advanced(shaped)).toHaveStyle({ color: "#f0ad4e" });
  expect(within(plain).getByLabelText("First match")).toHaveStyle({
    color: "#f0ad4e",
  });
});

test("the advanced mode icon reads 26.7.10's advanced fields", () => {
  const form = {
    sections: [
      {
        children: [
          { id: "rule.sequence", advanced: "true" },
          { id: "rule.interfacenot", advanced: "true" },
          { id: "rule.received-on-not", advanced: "true" },
          { id: "rule.statetype", advanced: "false" },
          { id: "rule.max", advanced: "true" },
          { id: "", advanced: "true" },
        ],
      },
    ],
  };
  expect(advancedIds(form)).toEqual([
    "icmptype",
    "icmp6type",
    "statetype",
    "max",
  ]);
});
