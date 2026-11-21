import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { recording, stubFetch } from "../../test/recorded";
import { FirewallMigration } from "./firewall_migration";

const API = "/api/firewall/migration/";

function serve(rules: number, outbound: number) {
  return stubFetch(({ url, method }) => {
    const path = url.replace(/\/$/, "");
    const count = (value: number) =>
      new Response(JSON.stringify({ status: "ok", count: value }), {
        status: 200,
      });
    if (path === `${API}count_rules` && method === "POST") return count(rules);
    if (path === `${API}count_outbound` && method === "POST")
      return count(outbound);
    if (path === `${API}flush` && method === "POST")
      return new Response(recording("firewall_migration_flush").body, {
        status: 200,
      });
    return new Response("", { status: 404 });
  });
}

test("the migration page shows a tab per kind with rules", async () => {
  const assign = vi.fn();
  vi.stubGlobal("location", { ...window.location, assign });
  const sent = serve(1, 2);
  render(<FirewallMigration />);
  const rules = await screen.findByRole("tab", { name: "Firewall rules" });
  expect(
    screen.getByRole("tab", { name: "Outbound NAT rules" }),
  ).toBeInTheDocument();
  // The rules' tab is shown first, with the export and the count.
  expect(rules).toHaveAttribute("aria-selected", "true");
  const exported = screen.getByRole("link", { name: "Export current rules" });
  expect(exported).toHaveAttribute(
    "href",
    "/api/firewall/migration/download_rules",
  );
  // The step's count, beside its link.
  expect(
    within(exported.parentElement as HTMLElement).getByText("1"),
  ).toBeInTheDocument();
  // Remove asks first, then flushes and goes on to the rules page.
  await userEvent.click(screen.getByText("Remove all legacy firewall rules"));
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getByText(
      "Are you sure you want to remove all legacy firewall rules.",
    ),
  ).toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("button", { name: "Yes" }));
  await waitFor(() =>
    expect(assign).toHaveBeenCalledWith("/ui/firewall/filter/"),
  );
  expect(sent.filter((request) => request.url.endsWith("flush"))).toHaveLength(
    1,
  );
  vi.unstubAllGlobals();
});

test("a kind without legacy rules has no tab", async () => {
  serve(0, 2);
  render(<FirewallMigration />);
  const outbound = await screen.findByRole("tab", {
    name: "Outbound NAT rules",
  });
  expect(outbound).toHaveAttribute("aria-selected", "true");
  expect(
    screen.queryByRole("tab", { name: "Firewall rules" }),
  ).not.toBeInTheDocument();
});
