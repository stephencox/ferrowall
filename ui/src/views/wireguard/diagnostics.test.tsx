import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recording, stubFetch } from "../../test/recorded";
import { WireguardDiagnostics } from "./diagnostics";

function serve() {
  return stubFetch(({ url }) => {
    if (url.replace(/\/$/, "") === "/api/wireguard/service/show")
      return new Response(recording("wireguard_showlab_all").body, {
        status: 200,
      });
    return new Response("", { status: 404 });
  });
}

test("the status page shows online, stale and offline", async () => {
  serve();
  render(<WireguardDiagnostics />);
  expect(await screen.findByText("lab_peer_spare")).toBeVisible();
  // Up devices and peers seen in the last 300 seconds, a peer seen before that, and the
  // rest.
  expect(screen.getAllByLabelText("Online")).toHaveLength(4);
  expect(screen.getAllByLabelText("Stale")).toHaveLength(1);
  expect(screen.getAllByLabelText("Offline")).toHaveLength(3);
  const peer = screen.getByText("lab_peer_b").closest("tr");
  if (!peer) throw new Error("no row");
  expect(within(peer).getByText("10s")).toBeVisible();
  expect(within(peer).getByText("554.58 KB")).toBeVisible();
  expect(within(peer).getByText("1.21 KB")).toBeVisible();
  const quiet = screen.getByText("lab_peer_spare").closest("tr");
  if (!quiet) throw new Error("no row");
  // byteFormat() only for counts above 0.
  expect(within(quiet).getByText("0")).toBeVisible();
  expect(screen.getByText("1.00 TB")).toBeVisible();
});

test("the type filter reloads the grid", async () => {
  const sent = serve();
  render(<WireguardDiagnostics />);
  expect(await screen.findByText("lab_peer_spare")).toBeVisible();
  await userEvent.selectOptions(screen.getByLabelText("Type"), "Peer");
  await waitFor(() => {
    const last = sent.filter((r) => r.url.includes("service/show")).at(-1);
    expect((JSON.parse(last?.body ?? "{}") as { type?: unknown }).type).toEqual(
      ["peer"],
    );
  });
});
