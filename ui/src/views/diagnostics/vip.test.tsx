import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recording, stubFetch, type Sent } from "../../test/recorded";
import { DiagnosticsVip } from "./vip";

const API = "/api/diagnostics/interface/";

const posted = (sent: Sent[], url: string) =>
  sent
    .filter((request) => request.url === url && request.method === "POST")
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

test("the vip status page lists and enters maintenance", async () => {
  let maintained = false;
  const sent = stubFetch(({ url }) => {
    const ok = (name: string) =>
      new Response(recording(`diagnostics_vip_${name}`).body, { status: 200 });
    if (url === `${API}get_vip_status`)
      return ok(maintained ? "status_maintained" : "status");
    if (url === `${API}carp_status/maintenance`) {
      maintained = true;
      return ok("maintenance");
    }
    if (url === `${API}get_pfsync_nodes`) return ok("pfsync_nodes");
    return new Response("", { status: 404 });
  });
  render(<DiagnosticsVip />);
  expect(await screen.findByText("MASTER")).toBeVisible();
  expect(screen.getByText("1 (freq. 1/0)")).toBeVisible();
  // CARP only, at first.
  expect(posted(sent, `${API}get_vip_status`)[0]).toMatchObject({
    mode: ["carp"],
  });
  // From the search's own answer: CARP allowed, no maintenance, demotion 0.
  expect(
    screen.getByRole("button", { name: "Temporarily Disable CARP" }),
  ).toBeVisible();
  await userEvent.click(
    screen.getByRole("button", {
      name: "Enter Persistent CARP Maintenance Mode",
    }),
  );
  await waitFor(() =>
    expect(posted(sent, `${API}carp_status/maintenance`)).toHaveLength(1),
  );
  // Searched again: now in maintenance, demoted.
  expect(
    await screen.findByRole("button", {
      name: "Leave Persistent CARP Maintenance Mode",
    }),
  ).toBeVisible();
  expect(screen.getByText("240")).toBeVisible();
  // The pfsync nodes, this one ticked.
  await userEvent.click(screen.getByRole("tab", { name: "pfSync nodes" }));
  expect(await screen.findByText("67f6ff3b")).toBeVisible();
  expect(document.querySelector('[data-value="1"]')).not.toBeNull();
});
