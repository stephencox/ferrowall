import { render, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { recording } from "../../test/recorded";
import { described, ordered, UnboundStats } from "./stats";
import { serveUnbound } from "./testing";

const identity = (text: string) => text;

test("the counters table shows Total, each thread and Times from the recorded stats", async () => {
  serveUnbound({
    "/api/unbound/diagnostics/stats": () =>
      recording("unbound_diag_stats").body,
  });
  render(<UnboundStats />);
  const total = (await screen.findByRole("heading", { name: "Total" }))
    .parentElement;
  if (!total) throw new Error("no Total");
  expect(within(total).getByText("Queries:")).toBeVisible();
  expect(within(total).getByText("Cache hits:")).toBeVisible();
  expect(screen.getByRole("heading", { name: "Thread 0" })).toBeVisible();
  expect(screen.getByRole("heading", { name: "Times" })).toBeVisible();
  expect(screen.getByLabelText("Auto refresh")).toBeChecked();
});

test("total and time come first; a missing counter reads undefined", () => {
  expect(ordered(["thread1", "time", "thread0", "total"])).toEqual([
    "total",
    "time",
    "thread1",
    "thread0",
  ]);
  expect(described({ up: 12 }, { now: "Now", up: "Uptime" }, identity)).toEqual(
    [
      ["Now:", "undefined"],
      ["Uptime:", "12"],
    ],
  );
});

test("a failed answer draws no tables", async () => {
  serveUnbound({
    "/api/unbound/diagnostics/stats": () => '{"status":"failed"}',
  });
  render(<UnboundStats />);
  await screen.findByLabelText("Auto refresh");
  expect(screen.queryByRole("heading", { name: "Total" })).toBeNull();
});
