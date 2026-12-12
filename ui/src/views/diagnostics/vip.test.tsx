import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { hexToRgb } from "@mui/material/styles";
import { expect, test } from "vitest";
import { recording, stubFetch, type Sent } from "../../test/recorded";
import { Themed, theme } from "../../theme";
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

test("a BACKUP state's icon is drawn in text.disabled, not the disabled colour", async () => {
  stubFetch(({ url }) => {
    if (url === `${API}get_vip_status`) {
      const body = JSON.parse(recording("diagnostics_vip_status").body) as {
        rows: Record<string, string>[];
      };
      body.rows = body.rows.map((row) => ({
        ...row,
        status: "BACKUP",
        status_txt: "BACKUP",
      }));
      return new Response(JSON.stringify(body), { status: 200 });
    }
    return new Response("", { status: 404 });
  });
  render(
    <Themed>
      <DiagnosticsVip />
    </Themed>,
  );
  const cell = (await screen.findByText("BACKUP")).closest("div");
  const icon = cell?.querySelector("svg");
  if (!icon) throw new Error("no icon");
  expect(icon).not.toHaveClass("MuiSvgIcon-colorDisabled");
  // The light scheme's, as jsdom matches no `prefers-color-scheme: dark`.
  expect(getComputedStyle(icon).color).toBe(
    hexToRgb(theme.palette.text.disabled),
  );
});

test("the page searches once, not again on each render its answer causes", async () => {
  const sent = stubFetch(({ url }) =>
    url === `${API}get_vip_status`
      ? new Response(recording("diagnostics_vip_status").body, {
          status: 200,
        })
      : new Response("", { status: 404 }),
  );
  render(<DiagnosticsVip />);
  // The answer's CARP status is shown: the page has set its state from it.
  expect(
    await screen.findByRole("button", { name: "Temporarily Disable CARP" }),
  ).toBeVisible();
  const searches = () => posted(sent, `${API}get_vip_status`).length;
  await new Promise((resolve) => setTimeout(resolve, 300));
  expect(searches()).toBe(1);
  await new Promise((resolve) => setTimeout(resolve, 500));
  expect(searches()).toBe(1);
});
