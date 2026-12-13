import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { stubFetch } from "../../test/recorded";
import { TrafficShaperStatistics } from "./statistics";

const RULE = {
  description: "lan to wan",
  pkts: 40,
  bytes: 4000,
  accessed: "2026-12-13 10:00:00",
  accessed_epoch: 100,
};
const ITEMS = [
  { type: "pipe", id: "1", description: "Upload", bw: "10 Mbit/s", delay: "5" },
  {
    type: "queue",
    id: "1.1",
    description: "Bulk",
    weight: "50",
    queue_params: "some params",
    rules: [RULE],
    flows: [
      {
        Prot: "TCP",
        Source: "10.0.0.2:4000",
        Destination: "192.0.2.9:443",
        pkt: 12,
        bytes: 1500,
        drop_pkt: 0,
        drop_bytes: 0,
      },
    ],
  },
];

function serve(items: unknown[] = ITEMS) {
  stubFetch(({ url }) =>
    url.startsWith("/api/trafficshaper/service/statistics")
      ? new Response(JSON.stringify({ status: "ok", items }), { status: 200 })
      : new Response("", { status: 404 }),
  );
}

/** `matchMedia` answering MUI's queries as a phone (below `sm`) does. */
function phone() {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addListener: () => undefined,
    removeListener: () => undefined,
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
    dispatchEvent: () => false,
  }));
}

const cards = () => document.querySelectorAll<HTMLElement>("[data-card]");

test("on a phone a pipe and its queue are cards, the queue indented", async () => {
  phone();
  serve();
  render(<TrafficShaperStatistics />);
  await waitFor(() => expect(cards()).toHaveLength(2));
  expect(document.querySelector("table")).toBeNull();
  const [pipe, queue] = [...cards()];
  if (!pipe || !queue) throw new Error("no cards");
  expect(within(pipe).getByText("Upload")).toBeVisible();
  expect(pipe.textContent).toContain("10 Mbit/s");
  expect(pipe.style.marginLeft).toBe("");
  expect(within(queue).getByText("Bulk")).toBeVisible();
  expect(queue.textContent).toContain("1.1");
  expect(queue.textContent).toContain("50");
  // The icon column stays: it tells a queue from a rule.
  expect(queue.querySelector("svg")).not.toBeNull();
  expect(getComputedStyle(queue).marginLeft).not.toBe(
    getComputedStyle(pipe).marginLeft,
  );
  // The Bandwidth tooltip still answers.
  await userEvent.hover(within(pipe).getByTestId("InfoOutlinedIcon"));
  expect(await screen.findByText("Delay (ms): 5")).toBeVisible();
});

test("on a phone the rules and the flows open inside the cards", async () => {
  phone();
  serve();
  render(<TrafficShaperStatistics />);
  await waitFor(() => expect(cards()).toHaveLength(2));
  await userEvent.click(screen.getByLabelText("Show rules"));
  await userEvent.click(screen.getByLabelText("Show active flows"));
  await waitFor(() => expect(cards()).toHaveLength(3));
  const queue = cards()[1];
  const rule = cards()[2];
  if (!queue || !rule) throw new Error("no cards");
  expect(within(rule).getByText("lan to wan")).toBeVisible();
  expect(queue.textContent).toContain("Current Activity");
  for (const line of [
    "Proto: TCP",
    "Source: 10.0.0.2:4000",
    "Destination: 192.0.2.9:443",
    "Pkt: 12",
    "Bytes: 1.50k",
    "Drop Pkt: 0",
    "Drop Bytes: 0",
  ])
    expect(queue.textContent).toContain(line);
});

test("on a phone the Legend shows", async () => {
  phone();
  serve();
  render(<TrafficShaperStatistics />);
  await waitFor(() => expect(cards()).toHaveLength(2));
  for (const word of ["Legend", "Pipe", "Queue", "Rule"])
    expect(screen.getByText(word)).toBeVisible();
});

test("a shaper with nothing to list draws no loading row, Loading shows first", async () => {
  phone();
  serve([]);
  render(<TrafficShaperStatistics />);
  expect(screen.getByText("Loading")).toBeVisible();
  await waitFor(() => expect(screen.queryByText("Loading")).toBeNull());
  expect(cards()).toHaveLength(0);
});

test("on a phone a card names its counts, and an empty one keeps its place", async () => {
  phone();
  serve([
    ...ITEMS,
    {
      type: "queue",
      id: "1.2",
      description: "Idle",
      weight: "10",
      queue_params: "p",
      rules: [
        {
          description: "r",
          pkts: 0,
          bytes: 4000,
          accessed: "now",
          accessed_epoch: 5,
        },
      ],
    },
  ]);
  render(<TrafficShaperStatistics />);
  await waitFor(() => expect(cards()).toHaveLength(3));
  const [pipe, bulk, idle] = [...cards()];
  if (!pipe || !bulk || !idle) throw new Error("no cards");
  expect(pipe.textContent).toContain("Packets:");
  expect(pipe.textContent).toContain("Bytes:");
  expect(pipe.textContent).toContain("#: 1");
  expect(bulk.textContent).toContain("Packets: 40");
  expect(bulk.textContent).toContain("Bytes: 4.00k");
  // Packets is empty (no packets counted), and bytes stays bytes.
  expect(idle.textContent).toMatch(/Packets:\s*·\s*Bytes: 4\.00k/);
  expect(idle.textContent).toContain("Accessed: now");
});
