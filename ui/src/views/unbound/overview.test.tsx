import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { cardsOf, grids, phone } from "../../test/phone";
import { recording } from "../../test/recorded";
import {
  clientSeries,
  quickAction,
  querySeries,
  UnboundOverview,
} from "./overview";
import { distinct, posted, serveUnbound } from "./testing";

const identity = (text: string) => text;

function serve() {
  return serveUnbound({
    "/api/unbound/overview/is_enabled": () =>
      recording("unbound_overview_is_enabled").body,
    "/api/unbound/overview/get_policies": () =>
      distinct(recording("unbound_overview_policies").body),
    "/api/unbound/overview/totals/10": () =>
      recording("unbound_overview_totals").body,
    "/api/unbound/overview/rolling/24": () =>
      recording("unbound_overview_rolling").body,
    "/api/unbound/overview/rolling/24/1": () => "[]",
    "/api/unbound/overview/search_queries": () =>
      recording("unbound_overview_queries").body,
    "/api/unbound/settings/update_blocklist": () => '{"status":"OK"}',
  });
}

test("the query log's quick action blocks a passed domain with type=blocklists", async () => {
  const sent = serve();
  render(<UnboundOverview />);
  await userEvent.click(await screen.findByRole("tab", { name: "Details" }));
  const [first] = await screen.findAllByText("lab-a.lab.internal.");
  const row = first?.closest("tr");
  if (!row) throw new Error("no query row");
  await userEvent.click(
    within(row).getByRole("button", { name: "Quick action" }),
  );
  const dialog = await screen.findByRole("dialog");
  expect(dialog).not.toHaveClass("MuiDialog-paperFullScreen");
  await userEvent.click(
    await within(dialog).findByRole("button", { name: "Block" }),
  );
  await waitFor(() =>
    expect(posted(sent, "/api/unbound/settings/update_blocklist")).toHaveLength(
      1,
    ),
  );
  const [request] = posted(sent, "/api/unbound/settings/update_blocklist");
  expect(JSON.parse(request?.body ?? "{}")).toMatchObject({
    domain: "lab-a.lab.internal",
    type: "blocklists",
  });
});

test("the overview shows the recorded totals and top domains", async () => {
  serve();
  render(<UnboundOverview />);
  expect(await screen.findByText("Top passed domains")).toBeVisible();
  expect(await screen.findByText(/1\. lab-a\.lab\.internal\./)).toBeVisible();
  expect(screen.getByText("Size of blocklist")).toBeVisible();
});

test("with statistics off only Settings shows, under the warning", async () => {
  serveUnbound({
    "/api/unbound/overview/is_enabled": () => '{"enabled":"0"}',
  });
  render(<UnboundOverview />);
  expect(
    await screen.findByText("Local gathering of statistics is not enabled."),
  ).toBeVisible();
  expect(screen.queryByRole("tab", { name: "Overview" })).toBeNull();
  expect(screen.getByRole("tab", { name: "Settings" })).toBeVisible();
});

test("the charts' series follow formatQueryData() and formatClientData()", () => {
  const [total, blocked] = querySeries(
    { "600": { total: 3, blocked: 0 } },
    "24",
    true,
    identity,
  );
  expect(total?.points).toEqual([
    { x: 600_000, y: 3 },
    { x: 1_200_000, y: 0.1 },
  ]);
  expect(blocked?.points[0]).toEqual({ x: 600_000, y: 0.1 });
  const [client] = clientSeries(
    { "60": { "192.0.2.5": { count: 2, hostname: "lab" } }, "120": {} },
    "1",
    false,
  );
  expect(client?.label).toBe("lab");
  expect(client?.points).toEqual([
    { x: 60_000, y: 2, r: 4, z: "192.0.2.5" },
    { x: 120_000, y: null, r: 0, z: null },
    { x: 180_000, y: null, r: 0 },
  ]);
});

test("the quick action allows what a policy blocks and blocks the rest", () => {
  const policy = { blocklists: "x.lab", allowlists: "ok.lab", type: "ag" };
  expect(quickAction(policy, "p", "x.lab", "Pass", "", "")).toBe("allow");
  expect(quickAction(policy, "p", "y.lab", "Pass", "", "")).toBe("block");
  expect(quickAction(policy, "p", "ok.lab", "Block", "p", "")).toBe("block");
  expect(quickAction(policy, "p", "z.lab", "Block", "p", "")).toBe("allow");
  expect(quickAction(policy, "p", "z.lab", "Block", "q", "ag")).toBe("allow");
  expect(quickAction(policy, "p", "z.lab", "Block", "q", "")).toBe("block");
});

test("on a phone the policies are cards, Block one tap away", async () => {
  phone();
  const sent = serve();
  render(<UnboundOverview />);
  await userEvent.click(await screen.findByRole("tab", { name: "Details" }));
  const [first] = await screen.findAllByText(/lab-a\.lab\.internal\./);
  const card = first?.closest<HTMLElement>("[data-card]");
  if (!card) throw new Error("no query card");
  await userEvent.click(
    within(card).getByRole("button", { name: "Quick action" }),
  );
  const dialog = await screen.findByRole("dialog");
  expect(dialog).toHaveClass("MuiDialog-paperFullScreen");
  await within(dialog).findByText("lab_policy");
  const [list] = grids(dialog);
  expect(list?.querySelector("table")).toBeNull();
  const cards = cardsOf(list);
  expect(cards).toHaveLength(1);
  await userEvent.click(
    within(cards[0] as HTMLElement).getByRole("button", { name: "Actions" }),
  );
  await userEvent.click(await screen.findByRole("menuitem", { name: "Block" }));
  await waitFor(() =>
    expect(posted(sent, "/api/unbound/settings/update_blocklist")).toHaveLength(
      1,
    ),
  );
});
