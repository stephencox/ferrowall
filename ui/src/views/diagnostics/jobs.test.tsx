import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { cardsOf, grids, phone } from "../../test/phone";
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";
import { DiagnosticsPacketCapture } from "./packetcapture";
import { DiagnosticsPing } from "./ping";

const posts = (sent: Sent[]) =>
  sent.filter(({ method }) => method === "POST").map(({ url }) => url);

/** The page's form, `get`, `set` and the job commands from the throwaway's recordings;
 * `search_jobs` with the recorded job as `status`. */
function stub(form: string, api: string, kind: string, status: string) {
  const prefix = `diagnostics_jobs_${kind}_`;
  return stubFetch(({ url }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    if (url === `/ferrowall/forms/OPNsense/Diagnostics/${form}`)
      return ok(JSON.stringify(recordedForm(`OPNsense/Diagnostics/${form}`)));
    if (url === `${api}get`) return ok(recording(`${prefix}get`).body);
    if (url === `${api}set`) return ok(recording(`${prefix}set`).body);
    if (url === `${api}search_jobs`)
      return ok(
        recording(`${prefix}search_jobs`).body.replace(
          '"status":"stopped"',
          `"status":"${status}"`,
        ),
      );
    for (const command of ["start", "stop", "remove"])
      if (url.startsWith(`${api}${command}/`))
        return ok(recording(`${prefix}${command}`).body);
    if (url.startsWith(`${api}view/`))
      return ok(recording(`${prefix}view`).body);
    if (url.startsWith(`${api}mac_info/`))
      return ok(recording(`${prefix}mac_info`).body);
    return new Response("", { status: 404 });
  });
}

test("the ping page starts and stops a job", async () => {
  const api = "/api/diagnostics/ping/";
  const sent = stub("ping", api, "ping", "running");
  render(<DiagnosticsPing />);
  await userEvent.click(await screen.findByRole("button", { name: "Start" }));
  // Saved, started, then the jobs shown.
  const job = (await screen.findByText("127.0.0.1")).closest("tr");
  if (!job) throw new Error("no job");
  expect(posts(sent).slice(0, 2)).toEqual([`${api}set`, `${api}start/<uuid>`]);
  expect(within(job).queryByRole("button", { name: "(re)start" })).toBeNull();
  await userEvent.click(within(job).getByRole("button", { name: "stop" }));
  await waitFor(() => expect(posts(sent)).toContain(`${api}stop/<uuid>`));
});

test("the capture page starts, views and downloads", async () => {
  const api = "/api/diagnostics/packet_capture/";
  const sent = stub("packetcapture", api, "capture", "stopped");
  const assign = vi.fn();
  vi.stubGlobal("location", { ...window.location, assign });
  render(<DiagnosticsPacketCapture />);
  await userEvent.click(await screen.findByRole("button", { name: "Start" }));
  const job = (await screen.findByText("lab capture")).closest("tr");
  if (!job) throw new Error("no job");
  expect(posts(sent).slice(0, 2)).toEqual([`${api}set`, `${api}start/<uuid>`]);
  // The packets, as configd's view escaped them shown as text.
  await userEvent.click(
    within(job).getByRole("button", { name: "view capture" }),
  );
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getAllByText(
      /10\.0\.2\.15 > 10\.0\.2\.2: ICMP echo request/,
    )[0],
  ).toBeVisible();
  expect(within(dialog).getAllByText("LAN")[0]).toBeVisible();
  expect(sent.some(({ url }) => url === `${api}view/<uuid>/normal`)).toBe(true);
  // An address hovered asks what configd knows of it, once.
  const [source] = within(dialog).getAllByText("52:54:00:12:34:56");
  if (!source) throw new Error("no address");
  await userEvent.hover(source);
  await userEvent.unhover(source);
  await userEvent.hover(source);
  await waitFor(() =>
    expect(
      sent.filter(({ url }) => url.startsWith(`${api}mac_info/`)),
    ).toHaveLength(1),
  );
  await userEvent.click(within(dialog).getByRole("button", { name: "Close" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await userEvent.click(
    within(job).getByRole("button", { name: "download capture" }),
  );
  expect(assign).toHaveBeenCalledWith(`${api}download/<uuid>`);
  vi.unstubAllGlobals();
});

test("on a phone the captured packets are cards", async () => {
  const api = "/api/diagnostics/packet_capture/";
  phone();
  stub("packetcapture", api, "capture", "stopped");
  render(<DiagnosticsPacketCapture />);
  await userEvent.click(await screen.findByRole("button", { name: "Start" }));
  const job = (await screen.findByText("lab capture")).closest<HTMLElement>(
    "[data-card]",
  );
  if (!job) throw new Error("no job");
  await userEvent.click(
    within(job).getByRole("button", { name: "view capture" }),
  );
  const dialog = await screen.findByRole("dialog");
  await within(dialog).findAllByText("LAN");
  const [list] = grids(dialog);
  expect(list?.querySelector("table")).toBeNull();
  const cards = cardsOf(list);
  expect(cards.length).toBeGreaterThan(0);
  expect(cards[0]?.textContent).toContain("SRC: 52:54:00:12:34:56");
  expect(cards[0]?.textContent).toContain("DST: ");
});
