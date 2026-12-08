import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { renderWidget } from "../../test/widget";
import { Services } from "./Services";

afterEach(() => vi.unstubAllGlobals());

const PATH = "/api/core/service/search";
const TRANSLATIONS = {
  title: "Services",
  noservices: "No services found",
  running: "running",
  stopped: "stopped",
  restart: "Restart",
  stop: "Stop",
  start: "Start",
};
const ROWS = [
  { id: "b", description: "Bravo", locked: 0, running: 0 },
  { id: "a", description: "Alpha", locked: 0, running: 1 },
  { id: "c", description: "Charlie", locked: 1, running: 1 },
];

const controls = (row: HTMLElement) =>
  within(row)
    .getAllByRole("button")
    .map((button) => button.getAttribute("aria-label"));

test("services sorted with their controls", async () => {
  renderWidget(
    Services,
    { [PATH]: { rows: ROWS } },
    {
      translations: TRANSLATIONS,
    },
  );
  await screen.findByText("Alpha");
  const rows = screen.getAllByRole("row");
  expect(rows.map((row) => row.getAttribute("title"))).toEqual([
    "Alpha (running)",
    "Bravo (stopped)",
    "Charlie (running)",
  ]);
  expect(controls(rows[0] as HTMLElement)).toEqual([
    "Stop: Alpha",
    "Restart: Alpha",
  ]);
  expect(controls(rows[1] as HTMLElement)).toEqual(["Start: Bravo"]);
  expect(controls(rows[2] as HTMLElement)).toEqual(["Restart: Charlie"]);
  expect(Services.maxHeight).toBe(650);
});

test("a service action locks the list until it is done", async () => {
  const asked: string[] = [];
  let finish: () => void = () => undefined;
  const { redraw } = renderWidget(Services, {}, { translations: TRANSLATIONS });
  // renderWidget stubbed fetch first; the test's own stub answers instead.
  vi.stubGlobal(
    "fetch",
    vi.fn((url: string, init: RequestInit = {}) => {
      asked.push(`${init.method ?? "GET"} ${url}`);
      if (init.method === "POST")
        return new Promise<Response>((resolve) => {
          finish = () =>
            resolve(new Response('{"response":"OK"}', { status: 200 }));
        });
      return Promise.resolve(
        new Response(JSON.stringify({ rows: ROWS }), { status: 200 }),
      );
    }),
  );
  redraw({ tick: 1 });
  await screen.findByText("Alpha");
  asked.length = 0;
  await userEvent.click(screen.getByRole("button", { name: "Stop: Alpha" }));
  expect(asked).toEqual(["POST /api/core/service/stop/a"]);
  expect(screen.getByRole("progressbar")).toBeVisible();
  redraw({ tick: 2 });
  await userEvent.click(screen.getByRole("button", { name: "Start: Bravo" }));
  expect(asked).toEqual(["POST /api/core/service/stop/a"]);
  await act(async () => {
    finish();
    await Promise.resolve();
  });
  await vi.waitFor(() =>
    expect(asked).toEqual(["POST /api/core/service/stop/a", `GET ${PATH}`]),
  );
  expect(screen.queryByRole("progressbar")).toBeNull();
});

test("no services links to the services page", async () => {
  renderWidget(
    Services,
    { [PATH]: { rows: [] } },
    {
      translations: TRANSLATIONS,
    },
  );
  expect(
    await screen.findByRole("link", { name: "No services found" }),
  ).toHaveAttribute("href", "/ui/core/service");
});
