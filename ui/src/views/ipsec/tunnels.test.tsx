import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recording, stubFetch, type Sent } from "../../test/recorded";
import { IpsecTunnels } from "./tunnels";

const API = "/api/ipsec/";

function serve(state: { dirty: boolean }) {
  return stubFetch(({ url, method, body }) => {
    const ok = (name: string) =>
      new Response(recording(`ipsec_tunnel_${name}`).body, { status: 200 });
    const path = url.replace(/\/$/, "");
    if (path === "/ferrowall/shell")
      return new Response(
        JSON.stringify({
          user: "root",
          hostname: "lab",
          language: "en_US",
          php_gui: { protocol: "http", port: "80" },
          product_version: "26.7",
        }),
        { status: 200 },
      );
    if (path === `${API}legacy_subsystem/status`)
      return ok(state.dirty ? "status_dirty" : "status");
    if (path === `${API}legacy_subsystem/apply_config` && method === "POST") {
      state.dirty = false;
      return ok("apply");
    }
    if (path === `${API}tunnel/search_phase1`) return ok("search_phase1");
    if (path === `${API}tunnel/search_phase2`) {
      const ikeid = (JSON.parse(body ?? "{}") as { ikeid?: unknown }).ikeid;
      return ok(
        ikeid === 1
          ? "search_phase2_1"
          : ikeid === 2
            ? "search_phase2_loose"
            : "search_phase2_none",
      );
    }
    if (path === `${API}service/status`)
      return new Response(recording("ipsec_service_status").body, {
        status: 200,
      });
    return new Response("", { status: 404 });
  });
}

const phase2Searches = (sent: Sent[]) =>
  sent
    .filter(({ url }) => url.startsWith(`${API}tunnel/search_phase2`))
    .map(({ body }) => (JSON.parse(body ?? "{}") as { ikeid?: unknown }).ikeid);

test("the tunnels view lists each phase1's phase2s", async () => {
  const sent = serve({ dirty: false });
  render(<IpsecTunnels />);
  expect(
    await screen.findByText(
      "This component is reaching the end of the line, official maintenance will end as of version 26.1",
    ),
  ).toBeVisible();
  const phase1 = (await screen.findByText("lab_legacy_off")).closest("tr");
  if (!phase1) throw new Error("no row");
  // The first phase 1 is selected: its phase 2 entries only.
  expect(await screen.findByText("lab_legacy_tunnel")).toBeVisible();
  expect(screen.getByText("lab_legacy_spd")).toBeVisible();
  expect(screen.queryByText("lab_legacy_route")).toBeNull();
  const second = screen.getByText("lab_legacy_vti").closest("tr");
  if (!second) throw new Error("no row");
  await userEvent.click(within(second).getByRole("button", { name: "Select" }));
  expect(await screen.findByText("lab_legacy_route")).toBeVisible();
  await waitFor(() =>
    expect(screen.queryByText("lab_legacy_tunnel")).toBeNull(),
  );
  expect(phase2Searches(sent)).toEqual(expect.arrayContaining([1, 2]));
  // The legacy pages edit them, as the stock buttons link.
  expect(within(second).getByRole("link", { name: "Edit" })).toHaveAttribute(
    "href",
    "/vpn_ipsec_phase1.php?p1index=1",
  );
  expect(screen.getByLabelText("Enable IPsec")).toBeChecked();
});

test("the apply bar shows while dirty", async () => {
  const sent = serve({ dirty: true });
  render(<IpsecTunnels />);
  expect(
    await screen.findByText(/The IPsec tunnel configuration has been changed/),
  ).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Apply changes" }));
  expect(
    await screen.findByText("The changes have been applied successfully."),
  ).toBeVisible();
  await waitFor(() =>
    expect(
      screen.queryByText(/The IPsec tunnel configuration has been changed/),
    ).toBeNull(),
  );
  expect(sent.filter(({ url }) => url.includes("apply_config"))).toHaveLength(
    1,
  );
});

test("the view searches and asks the status once per answer, not on every render", async () => {
  const sent = serve({ dirty: false });
  render(<IpsecTunnels />);
  expect(await screen.findByText("lab_legacy_tunnel")).toBeVisible();
  const counts = () => ({
    phase1: sent.filter(({ url }) =>
      url.startsWith(`${API}tunnel/search_phase1`),
    ).length,
    phase2: phase2Searches(sent).length,
    status: sent.filter(
      ({ url, method }) =>
        url.startsWith(`${API}legacy_subsystem/status`) && method === "POST",
    ).length,
  });
  await new Promise((resolve) => setTimeout(resolve, 300));
  const settled = counts();
  // Phase 1 once; phase 2 before a phase 1 is picked and for the first one; the status on
  // load and after each of those three answers.
  expect(settled).toEqual({ phase1: 1, phase2: 2, status: 4 });
  await new Promise((resolve) => setTimeout(resolve, 500));
  expect(counts()).toEqual(settled);
});
