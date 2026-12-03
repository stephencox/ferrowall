import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { IpsecLeases } from "./leases";
import { IpsecSad } from "./sad";
import { IpsecSessions } from "./sessions";
import { IpsecSpd } from "./spd";

const ok = (name: string) =>
  new Response(recording(`ipsec_status_${name}`).body, { status: 200 });

function serve() {
  return stubFetch(({ url, method }) => {
    const path = url.replace(/\/$/, "");
    if (path === "/api/ipsec/sessions/search_phase1") return ok("phase1");
    if (path === "/api/ipsec/sessions/search_phase2") return ok("phase2_a");
    if (path.startsWith("/api/ipsec/sessions/") && method === "POST")
      return new Response('{"result":"ok"}', { status: 200 });
    if (path === "/api/ipsec/leases/pools") return ok("pools");
    if (path === "/api/ipsec/leases/search") return ok("leases");
    if (path === "/api/ipsec/sad/search") return ok("sad");
    if (path === "/api/ipsec/spd/search") return ok("spd");
    if (path === "/api/ipsec/manual_spd/search")
      return new Response(recording("ipsec_manualspd_search").body, {
        status: 200,
      });
    if (path === "/ferrowall/forms/OPNsense/IPsec/dialogSPD")
      return new Response(
        JSON.stringify(recordedForm("OPNsense/IPsec/dialogSPD")),
        { status: 200 },
      );
    if (path === "/ferrowall/forms/OPNsense/IPsec/dialogSPD/grid/dialogSPD")
      return new Response(
        JSON.stringify(recordedForm("OPNsense/IPsec/dialogSPD", "grid")),
        { status: 200 },
      );
    if (path === "/api/ipsec/service/status")
      return new Response(recording("ipsec_service_status").body, {
        status: 200,
      });
    return new Response("", { status: 404 });
  });
}

const posts = (sent: Sent[], start: string) =>
  sent.filter(
    (request) => request.url.startsWith(start) && request.method === "POST",
  );

test("the sessions page shows a connection's phase2s and disconnects", async () => {
  const sent = serve();
  render(<IpsecSessions />);
  const row = (await screen.findByText("lab_ipsec_a")).closest("tr");
  if (!row) throw new Error("no row");
  // The first row is selected and connected: its phase 2 entries show.
  expect(await screen.findByText("c0000101")).toBeVisible();
  const phase2 = posts(sent, "/api/ipsec/sessions/search_phase2");
  expect(
    phase2.map(
      (request) => (JSON.parse(request.body ?? "{}") as { id?: string }).id,
    ),
  ).toContain("<uuid>");
  await userEvent.click(
    within(row).getByRole("button", { name: "Disconnect" }),
  );
  await waitFor(() =>
    expect(posts(sent, "/api/ipsec/sessions/disconnect/")).toHaveLength(1),
  );
  expect(
    within(row).getByRole("link", { name: "Search Logs" }),
  ).toHaveAttribute(
    "href",
    `/ui/diagnostics/log/core/ipsec#search=${encodeURIComponent("<uuid>")}`,
  );
});

test("the leases page filters by pool", async () => {
  const sent = serve();
  render(<IpsecLeases />);
  expect(await screen.findByText("user@lab.internal")).toBeVisible();
  const pools = screen.getByLabelText("Pool");
  await userEvent.selectOptions(pools, "lab_pool");
  await waitFor(() =>
    expect(
      posts(sent, "/api/ipsec/leases/search").map(
        (request) =>
          (JSON.parse(request.body ?? "{}") as { pool?: unknown }).pool,
      ),
    ).toContainEqual(["lab_pool"]),
  );
});

test("the SAD lists the kernel's SAs with their tunnels", async () => {
  serve();
  render(<IpsecSad />);
  const row = (await screen.findByText("00001001")).closest("tr");
  if (!row) throw new Error("no row");
  // reqid 11 is the legacy phase 2's: its ikeid, the descriptions as titles.
  expect(within(row).getByTitle("lab_legacy_tunnel")).toBeInTheDocument();
  expect(within(row).getByRole("button", { name: "Delete" })).toBeVisible();
});

test("the SPD lists the installed policies and the manual ones", async () => {
  serve();
  render(<IpsecSpd />);
  expect(
    (await screen.findAllByText("198.51.100.1[any]")).length,
  ).toBeGreaterThan(0);
  await userEvent.click(screen.getByRole("tab", { name: "Manual" }));
  expect(await screen.findByText("lab_spd")).toBeVisible();
});

test("the picked connection stays picked after its disconnect, and IKEv1 is marked", async () => {
  // The two recorded rows with names of their own (they are both masked), the second IKEv1.
  let names = 0;
  const phase1 = recording("ipsec_status_phase1")
    .body.replace(/<uuid>/g, () => `con${String(++names)}`)
    .replace(
      /"version":"IKEv2"(?![\s\S]*"version":"IKEv2")/,
      '"version":"IKEv1"',
    );
  stubFetch(({ url, method }) => {
    const path = url.replace(/\/$/, "");
    if (path === "/api/ipsec/sessions/search_phase1")
      return new Response(phase1, { status: 200 });
    if (path === "/api/ipsec/sessions/search_phase2") return ok("phase2_a");
    if (path.startsWith("/api/ipsec/sessions/") && method === "POST")
      return new Response('{"result":"ok"}', { status: 200 });
    if (path === "/api/ipsec/service/status")
      return new Response(recording("ipsec_service_status").body, {
        status: 200,
      });
    return new Response("", { status: 404 });
  });
  render(<IpsecSessions />);
  const second = (await screen.findByText("lab_ipsec_b")).closest("tr");
  if (!second) throw new Error("no row");
  expect(within(second).getByText("IKEv1 (deprecated)")).toBeVisible();
  await userEvent.click(within(second).getByRole("button", { name: "Select" }));
  await userEvent.click(
    within(second).getByRole("button", { name: "Disconnect" }),
  );
  await waitFor(() =>
    expect(
      within(screen.getByText("lab_ipsec_b").closest("tr") ?? second).getByRole(
        "button",
        { name: "Select" },
      ),
    ).toHaveAttribute("aria-pressed", "true"),
  );
  const first = screen.getByText("lab_ipsec_a").closest("tr");
  if (!first) throw new Error("no row");
  expect(within(first).getByRole("button", { name: "Select" })).toHaveAttribute(
    "aria-pressed",
    "false",
  );
});
