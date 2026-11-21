import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recording, stubFetch, type Sent } from "../../test/recorded";
import { DiagnosticsArp } from "./arp";
import { DiagnosticsNetstat } from "./treeview";

const API = "/api/diagnostics/interface/";

const posted = (sent: Sent[], url: string) =>
  sent
    .filter((request) => request.url === url && request.method === "POST")
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

test("the arp page searches and flushes", async () => {
  const sent = stubFetch(({ url }) => {
    const ok = (name: string) =>
      new Response(recording(`diagnostics_neighbors_${name}`).body, {
        status: 200,
      });
    if (url === `${API}search_arp/`) return ok("search_arp");
    if (url === `${API}flush_arp`) return ok("flush");
    return new Response("", { status: 404 });
  });
  render(<DiagnosticsArp />);
  const gateway = (await screen.findByText("10.0.2.2")).closest("tr");
  if (!gateway) throw new Error("no row");
  expect(within(gateway).getByText("LAN")).toBeVisible();
  expect(posted(sent, `${API}search_arp/`)[0]).toMatchObject({ resolve: "no" });
  // Name resolution searches again, asking for it.
  await userEvent.click(screen.getByLabelText("Name resolution"));
  await waitFor(() =>
    expect(posted(sent, `${API}search_arp/`).at(-1)).toMatchObject({
      resolve: "yes",
    }),
  );
  // Flush asks first.
  await userEvent.click(screen.getByRole("button", { name: "Flush" }));
  const dialog = await screen.findByRole("dialog");
  expect(posted(sent, `${API}flush_arp`)).toHaveLength(0);
  await userEvent.click(
    within(dialog).getByRole("button", { name: "Flush ARP Table" }),
  );
  await waitFor(() => expect(posted(sent, `${API}flush_arp`)).toHaveLength(1));
});

test("the netstat page shows each tab", async () => {
  const sent = stubFetch(({ url }) =>
    url.startsWith(API)
      ? new Response(
          JSON.stringify({
            statistics: { "[LAN] (vtnet0) / 10.0.2.15": { mtu: 1500 } },
          }),
          {
            status: 200,
          },
        )
      : new Response("", { status: 404 }),
  );
  render(<DiagnosticsNetstat tab="" />);
  for (const name of [
    "Bpf",
    "Interfaces",
    "Memory",
    "Netisr",
    "Protocol",
    "Sockets",
  ])
    expect(await screen.findByRole("tab", { name })).toBeVisible();
  // Interfaces at first.
  await waitFor(() =>
    expect(
      sent.some((request) => request.url === `${API}get_interface_statistics`),
    ).toBe(true),
  );
  await userEvent.click(screen.getByRole("tab", { name: "Sockets" }));
  await waitFor(() =>
    expect(
      sent.some((request) => request.url === `${API}get_socket_statistics`),
    ).toBe(true),
  );
});
