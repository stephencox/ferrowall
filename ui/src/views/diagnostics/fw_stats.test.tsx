import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import { cardsOf, grids, phone } from "../../test/phone";
import { stubFetch } from "../../test/recorded";
import { DiagnosticsFwStatistics } from "./treeview";
import { DiagnosticsFwStats } from "./fw_stats";

const API = "/api/diagnostics/firewall/";

beforeEach(() =>
  window.history.replaceState({}, "", "/ui/diagnostics/firewall/stats"),
);

test("the overview charts the counts", async () => {
  const sent = stubFetch(({ url }) => {
    const json = (value: unknown) =>
      new Response(JSON.stringify(value), { status: 200 });
    if (url.startsWith(`${API}stats?group_by=action`))
      return json([
        { label: "pass", value: 1607 },
        { label: "block", value: 3 },
      ]);
    if (url.startsWith(`${API}stats?group_by=dstport`))
      return json([
        { label: 53, value: 1524 },
        { label: 22, value: 84 },
      ]);
    return json([]);
  });
  render(<DiagnosticsFwStats />);
  const table = await screen.findByRole("table");
  expect(within(table).getByText("Actions")).toBeVisible();
  const pass = (await within(table).findByText("pass")).closest("tr");
  if (!pass) throw new Error("no row");
  expect(within(pass).getByText("1607")).toBeVisible();
  // The donut: a slice each, labelled with its share where it is 5% or more.
  expect(screen.getByLabelText("pass: 1607")).toBeInTheDocument();
  expect(screen.getByText("100%")).toBeInTheDocument();

  await userEvent.click(screen.getByRole("tab", { name: "Destination Ports" }));
  expect(await within(table).findByText("53")).toBeVisible();
  expect(within(table).getByText("Destination Ports")).toBeVisible();
  await waitFor(() => expect(window.location.hash).toBe("#dstport"));
  expect(sent.map((request) => request.url)).toContain(
    `${API}stats?group_by=dstport`,
  );
});

test("the statistics tabs show each section", async () => {
  const sent = stubFetch(
    ({ url }) =>
      new Response(
        JSON.stringify(
          url.endsWith("/memory")
            ? { memory: { states: 404700 } }
            : { info: { "state-table": { "current-entries": { total: 56 } } } },
        ),
        { status: 200 },
      ),
  );
  render(<DiagnosticsFwStatistics tab="" />);
  expect(await screen.findByRole("tab", { name: "info" })).toBeVisible();
  for (const name of ["memory", "timeouts", "interfaces", "rules"])
    expect(screen.getByRole("tab", { name })).toBeVisible();
  await userEvent.click(screen.getByRole("tab", { name: "memory" }));
  expect(await screen.findByText(/404700/)).toBeVisible();
  expect(sent.map((request) => request.url)).toContain(
    `${API}pf_statistics/memory`,
  );
});

test("on a phone the counts are cards", async () => {
  phone();
  stubFetch(
    ({ url }) =>
      new Response(
        JSON.stringify(
          url.startsWith(`${API}stats?group_by=action`)
            ? [
                { label: "pass", value: 1607 },
                { label: "block", value: 3 },
              ]
            : [],
        ),
        { status: 200 },
      ),
  );
  render(<DiagnosticsFwStats />);
  await screen.findByText("pass", { selector: "[data-card] *" });
  const [list] = grids();
  expect(list?.querySelector("table")).toBeNull();
  const cards = cardsOf(list);
  expect(cards).toHaveLength(2);
  expect(cards[0]?.textContent).toContain("1607");
});

test("a revisit shows the last counts at once, then the fresh ones", async () => {
  const json = (value: unknown) =>
    new Response(JSON.stringify(value), { status: 200 });
  stubFetch(() => json([{ label: "pass", value: 1607 }]));
  const first = render(<DiagnosticsFwStats />);
  await within(await screen.findByRole("table")).findByText("pass");
  first.unmount();

  const replies: ((response: Response) => void)[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(() => new Promise<Response>((reply) => replies.push(reply))),
  );
  render(<DiagnosticsFwStats />);
  const table = screen.getByRole("table");
  expect(within(table).getByText("pass")).toBeVisible();
  expect(
    screen.getByRole("progressbar", { name: "Updating" }),
  ).toBeInTheDocument();
  expect(replies).toHaveLength(1);
  replies[0]?.(json([{ label: "block", value: 3 }]));
  expect(await within(table).findByText("block")).toBeVisible();
  expect(within(table).queryByText("pass")).toBeNull();
  expect(screen.queryByRole("progressbar", { name: "Updating" })).toBeNull();
});
