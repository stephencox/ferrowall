import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { pageFor } from "../pages";
import { recording, stubFetch, type Sent } from "../test/recorded";
import { useWidgetData, type WidgetProps, type WidgetType } from "./Widget";
import { WidgetManager } from "./WidgetManager";

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const API = "/api/core/dashboard/";
const DASHBOARD = JSON.parse(recording("core_dashboard_get").body) as {
  modules: Array<{ id: string; translations: Record<string, string> }>;
  dashboard: { options: unknown; widgets: Array<Record<string, unknown>> };
};

function Fake({ config, tick }: WidgetProps) {
  return <span>{`drawn ${tick} ${JSON.stringify(config)}`}</span>;
}

function Broken(): never {
  throw new Error("broken");
}

const registry: Record<string, WidgetType> = {
  "SystemInformation.js": { component: Fake },
  "Memory.js": { component: Fake, minW: 1 },
  "Disk.js": { component: Fake, minW: 1 },
  "Cpu.js": { component: Broken },
  "HealthGraph.js": {
    component: Fake,
    options: () => ({
      graph: { type: "text", title: "Graph", default: "cpu" },
    }),
  },
  "Notes.js": {
    component: Fake,
    options: () => ({ note: { type: "textarea", default: "" } }),
  },
};

function serve(
  dashboard: unknown = DASHBOARD,
  save: () => Response = () =>
    new Response('{"result":"saved"}', { status: 200 }),
) {
  return stubFetch(({ url, method }) => {
    if (url === `${API}get_dashboard`)
      return new Response(JSON.stringify(dashboard), { status: 200 });
    if (url === `${API}get_defaults`)
      return new Response(recording("core_dashboard_defaults").body, {
        status: 200,
      });
    if (url === `${API}save_widgets` && method === "POST") return save();
    return new Response("{}", { status: 200 });
  });
}

const saved = (sent: Sent[]) =>
  sent
    .filter(
      ({ url, method }) => url === `${API}save_widgets` && method === "POST",
    )
    .map(({ body }) => JSON.parse(body ?? "{}") as Record<string, unknown>);

const frames = () =>
  screen.getAllByRole("region").map((frame) => ({
    title: frame.getAttribute("aria-label"),
    place: [
      Number(frame.parentElement?.dataset.x),
      Number(frame.parentElement?.dataset.w),
    ],
  }));

test("the saved layout is drawn in its places", async () => {
  serve();
  render(<WidgetManager registry={registry} />);
  await screen.findByRole("region", { name: "System Information" });
  // In stock's order (row, then column), titled from the metadata; Announcements kept.
  expect(frames()).toEqual([
    { title: "System Information", place: [0, 2] },
    { title: "Memory", place: [2, 1] },
    { title: "Disk", place: [3, 1] },
    { title: "Interface Statistics", place: [4, 4] },
    { title: "Firewall", place: [8, 4] },
    { title: "CPU", place: [0, 2] },
    { title: "Gateways", place: [2, 2] },
    { title: "Interfaces", place: [4, 4] },
    { title: "Traffic Graph", place: [8, 4] },
    { title: "Announcements", place: [2, 2] },
    { title: "Services", place: [4, 4] },
  ]);
  const memory = screen.getByRole("region", { name: "Memory" });
  expect(within(memory).getByText("drawn 0 {}")).toBeVisible();
  // A widget's page, linked when the metadata gives one.
  expect(
    within(screen.getByRole("region", { name: "Interfaces" })).getByRole(
      "link",
    ),
  ).toHaveAttribute("href", "/ui/interfaces/overview");
  expect(within(memory).queryByRole("link")).toBeNull();
});

test("a widget that fails shows stock's message", async () => {
  serve();
  render(<WidgetManager registry={registry} />);
  // Cpu.js throws; Firewall.js isn't drawn by ferrowall yet.
  for (const name of ["CPU", "Firewall"]) {
    const frame = await screen.findByRole("region", { name });
    expect(within(frame).getByText("Failed to load widget")).toBeVisible();
  }
});

test("a stock layout draws as stock reads it", async () => {
  const sent = serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [
        // Legacy, without a place: last.
        { id: "notes" },
        {
          type: "healthgraph",
          id: "healthgraph-2",
          x: "0",
          y: 0,
          w: "4",
          widget: { graph: "memory" },
        },
        // A module ferrowall doesn't draw yet: shown failed, kept on save.
        { id: "firewall", x: 4, y: 0, w: 4, minW: 2 },
      ],
    },
  });
  render(<WidgetManager registry={registry} />);
  await screen.findByRole("region", { name: "Health Graph" });
  expect(frames()).toEqual([
    { title: "Health Graph", place: [0, 4] },
    { title: "Firewall", place: [4, 4] },
    { title: "Notes", place: [0, 2] },
  ]);
  expect(screen.getByText('drawn 0 {"graph":"memory"}')).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(screen.getByRole("button", { name: "→: Notes" }));
  await userEvent.click(await screen.findByRole("button", { name: "Save" }));
  await waitFor(() => expect(saved(sent)).toHaveLength(1));
  const widgets = saved(sent)[0]?.widgets as Array<Record<string, unknown>>;
  expect(widgets.map(({ id, type, x, w }) => [id, type, x, w])).toEqual([
    ["notes", "notes", 1, 2],
    ["healthgraph-2", "healthgraph", 0, 4],
    ["firewall", "firewall", 4, 4],
  ]);
  expect(widgets[1]?.widget).toEqual({ graph: "memory" });
  expect(widgets[2]?.minW).toBe(2);
});

test("edit mode adds, removes, duplicates and saves", async () => {
  const sent = serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [
        { id: "memory", x: 0, y: 0, w: 1 },
        {
          type: "healthgraph",
          id: "healthgraph",
          x: 1,
          y: 0,
          w: 4,
          widget: { graph: "memory" },
        },
      ],
    },
  });
  render(<WidgetManager registry={registry} />);
  await screen.findByRole("region", { name: "Memory" });
  expect(screen.queryByRole("button", { name: "Add Widget" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Remove: Memory" })).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  expect(screen.getByRole("button", { name: "Remove: Memory" })).toBeVisible();
  // No link while editing, and only the multiple Health Graph duplicates.
  expect(
    screen.queryByRole("button", { name: "Duplicate widget: Memory" }),
  ).toBeNull();
  await userEvent.click(
    screen.getByRole("button", { name: "Duplicate widget: Health Graph" }),
  );
  expect(screen.getAllByRole("region", { name: "Health Graph" })).toHaveLength(
    2,
  );
  // Add Widget lists what isn't shown, by title, and the multiple ones always.
  await userEvent.click(screen.getByRole("button", { name: "Add Widget" }));
  const dialog = screen.getByRole("dialog");
  const listed = within(dialog)
    .getAllByRole("checkbox")
    .map((box) => box.closest("label")?.textContent);
  expect(listed).toContain("Health Graph (2)");
  expect(listed).toContain("Notes");
  expect(listed).not.toContain("Memory");
  await userEvent.click(within(dialog).getByLabelText("Notes"));
  await userEvent.click(within(dialog).getByRole("button", { name: "Add" }));
  expect(await screen.findByRole("region", { name: "Notes" })).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Remove: Memory" }));
  expect(screen.queryByRole("region", { name: "Memory" })).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(saved(sent)).toHaveLength(1));
  const body = saved(sent)[0] as {
    options: unknown;
    widgets: Array<Record<string, unknown>>;
    layouts: Record<string, Record<string, unknown>>;
  };
  expect(body.options).toEqual([]);
  expect(body.widgets.map(({ type }) => type)).toEqual([
    "healthgraph",
    "healthgraph",
    "notes",
  ]);
  expect(body.widgets[1]?.id).toMatch(/^healthgraph-/);
  expect(body.widgets[1]?.widget).toEqual({ graph: "memory" });
  for (const widget of body.widgets)
    expect(Object.keys(widget).sort()).toEqual([
      "h",
      "id",
      "type",
      "w",
      "widget",
      "x",
      "y",
    ]);
  expect(Object.keys(body.layouts["12"] ?? {})).toHaveLength(3);
  // Saved: edit mode is left.
  await waitFor(() =>
    expect(screen.queryByRole("button", { name: "Add Widget" })).toBeNull(),
  );
});

test("Restore asks, then shows the default layout to save", async () => {
  const sent = serve({
    modules: DASHBOARD.modules,
    dashboard: { options: [], widgets: [{ id: "notes", x: 0, y: 0, w: 2 }] },
  });
  render(<WidgetManager registry={registry} />);
  await screen.findByRole("region", { name: "Notes" });
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(
    screen.getByRole("button", { name: "Restore default layout" }),
  );
  const dialog = screen.getByRole("dialog");
  expect(
    within(dialog).getByText(
      "Are you sure you want to restore the default widget layout?",
    ),
  ).toBeVisible();
  await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
  expect(
    await screen.findByRole("region", { name: "System Information" }),
  ).toBeVisible();
  expect(screen.queryByRole("region", { name: "Notes" })).toBeNull();
  // As stock: nothing is posted until Save.
  expect(sent.filter(({ method }) => method === "POST")).toEqual([]);
  expect(screen.getByRole("button", { name: "Save" })).toBeVisible();
});

test("moving and resizing in edit mode", async () => {
  serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [
        { id: "memory", x: 0, y: 0, w: 1 },
        { id: "notes", x: 0, y: 1, w: 2 },
      ],
    },
  });
  render(<WidgetManager registry={registry} />);
  await screen.findByRole("region", { name: "Memory" });
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  const place = (name: string) => {
    const item = screen.getByRole("region", { name }).parentElement;
    return [Number(item?.dataset.x), Number(item?.dataset.w)];
  };
  expect(place("Memory")).toEqual([0, 1]);
  await userEvent.click(screen.getByRole("button", { name: "+: Memory" }));
  expect(place("Memory")).toEqual([0, 2]);
  await userEvent.click(screen.getByRole("button", { name: "→: Memory" }));
  expect(place("Memory")).toEqual([1, 2]);
  await userEvent.click(screen.getByRole("button", { name: "−: Memory" }));
  expect(place("Memory")).toEqual([1, 1]);
  // Notes may not be narrower than two columns; nor go past the left edge.
  await userEvent.click(screen.getByRole("button", { name: "−: Notes" }));
  await userEvent.click(screen.getByRole("button", { name: "←: Notes" }));
  expect(place("Notes")).toEqual([0, 2]);
  // Up swaps it with the widget above it.
  await userEvent.click(screen.getByRole("button", { name: "↑: Notes" }));
  expect(frames().map(({ title }) => title)).toEqual(["Notes", "Memory"]);
  await userEvent.click(screen.getByRole("button", { name: "↓: Notes" }));
  expect(frames().map(({ title }) => title)).toEqual(["Memory", "Notes"]);
});

test("a save refused keeps the layout", async () => {
  serve(
    DASHBOARD,
    () =>
      new Response(
        JSON.stringify({
          errorMessage: "Dashboard size limit reached",
          errorTitle: "",
          errorLevel: "error",
        }),
        { status: 500 },
      ),
  );
  render(<WidgetManager registry={registry} />);
  await screen.findByRole("region", { name: "Memory" });
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(screen.getByRole("button", { name: "Remove: Memory" }));
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(await screen.findByText("Dashboard size limit reached")).toBeVisible();
  expect(screen.getByRole("button", { name: "Add Widget" })).toBeVisible();
  expect(screen.queryByRole("region", { name: "Memory" })).toBeNull();
});

function Ticking({ tick }: WidgetProps) {
  const data = useWidgetData<{ n: number }>("/api/lab/tick", tick);
  return <span>{`answer ${data?.n ?? "none"}`}</span>;
}

test("leaving the dashboard stops every widget", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  let asked = 0;
  stubFetch(({ url }) => {
    if (url === `${API}get_dashboard`)
      return new Response(
        JSON.stringify({
          modules: DASHBOARD.modules,
          dashboard: {
            options: [],
            widgets: [
              { id: "memory", x: 0, y: 0, w: 1 },
              { id: "disk", x: 1, y: 0, w: 1 },
            ],
          },
        }),
        { status: 200 },
      );
    if (url === "/api/lab/tick") {
      asked += 1;
      return new Response(JSON.stringify({ n: asked }), { status: 200 });
    }
    return new Response("{}", { status: 200 });
  });
  const ticking: Record<string, WidgetType> = {
    "Memory.js": { component: Ticking, tickTimeout: 1, minW: 1 },
    "Disk.js": { component: Ticking, tickTimeout: 1, minW: 1 },
  };
  const errors = vi.spyOn(console, "error");
  const { unmount } = render(<WidgetManager registry={ticking} />);
  await screen.findAllByText(/answer [0-9]/);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(2100);
  });
  expect(asked).toBeGreaterThanOrEqual(4);
  unmount();
  const before = asked;
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5000);
  });
  expect(asked).toBe(before);
  expect(errors).not.toHaveBeenCalled();
});

test("/ and /index.php show the dashboard", () => {
  const dashboard = pageFor("/ui/core/dashboard");
  expect(dashboard).toBeDefined();
  expect(pageFor("/")).toBe(dashboard);
  expect(pageFor("/index.php")).toBe(dashboard);
});

test("a change on a narrow grid is kept for that grid only", async () => {
  // The grid measured 700 px wide: three columns.
  class Observer {
    constructor(private readonly report: ResizeObserverCallback) {}
    observe(target: Element) {
      this.report(
        [
          {
            target,
            contentRect: { width: 700 },
          } as unknown as ResizeObserverEntry,
        ],
        this,
      );
    }
    disconnect() {}
    unobserve() {}
  }
  vi.stubGlobal("ResizeObserver", Observer);
  const sent = serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [
        { id: "memory", x: 0, y: 0, w: 1 },
        { id: "notes", x: 4, y: 0, w: 8 },
      ],
    },
  });
  render(<WidgetManager registry={registry} />);
  await screen.findByRole("region", { name: "Memory" });
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(screen.getByRole("button", { name: "→: Memory" }));
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(saved(sent)).toHaveLength(1));
  const body = saved(sent)[0] as {
    widgets: Array<Record<string, unknown>>;
    layouts: Record<string, Record<string, Record<string, number>>>;
  };
  // Three columns: memory moved from 0 to 1, notes at 1, two wide (8 × 3/12).
  expect(body.layouts["3"]?.memory).toMatchObject({ x: 1, w: 1 });
  expect(body.layouts["3"]?.notes).toMatchObject({ x: 1, w: 2 });
  // The twelve-column places stay as saved.
  expect(body.widgets.map(({ id, x, w }) => [id, x, w])).toEqual([
    ["memory", 0, 1],
    ["notes", 4, 8],
  ]);
});

test("a duplicate's id falls back as stock's does without randomUUID", async () => {
  vi.stubGlobal("crypto", {});
  const sent = serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [{ type: "healthgraph", id: "healthgraph", x: 0, y: 0, w: 4 }],
    },
  });
  render(<WidgetManager registry={registry} />);
  await screen.findByRole("region", { name: "Health Graph" });
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(
    screen.getByRole("button", { name: "Duplicate widget: Health Graph" }),
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(saved(sent)).toHaveLength(1));
  const widgets = saved(sent)[0]?.widgets as Array<Record<string, unknown>>;
  expect(widgets[1]?.id).toMatch(/^healthgraph-[0-9a-z]+-[0-9a-z]+$/);
});

test("moving works over a saved twelve-column layout whose heights have changed", async () => {
  serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [
        { id: "notes", x: 0, y: 0, w: 2 },
        { id: "memory", x: 0, y: 50, w: 2 },
        { id: "disk", x: 0, y: 60, w: 2 },
      ],
      // As a save leaves them: places measured when the widgets were shorter.
      layouts: {
        "12": {
          notes: { id: "notes", x: 0, y: 0, w: 2, h: 40 },
          memory: { id: "memory", x: 0, y: 50, w: 2, h: 5 },
          disk: { id: "disk", x: 0, y: 60, w: 2, h: 5 },
        },
      },
    },
  });
  render(<WidgetManager registry={registry} />);
  await screen.findByRole("region", { name: "Disk" });
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(screen.getByRole("button", { name: "↑: Disk" }));
  expect(frames().map(({ title }) => title)).toEqual([
    "Notes",
    "Disk",
    "Memory",
  ]);
  await userEvent.click(screen.getByRole("button", { name: "↓: Notes" }));
  expect(frames().map(({ title }) => title)).toEqual([
    "Disk",
    "Notes",
    "Memory",
  ]);
});

test("a save keeps the saved height of a widget ferrowall doesn't draw", async () => {
  // Measured, as in a browser: a wide grid, each widget its drawn (here 0 px) height.
  class Observer {
    constructor(private readonly report: ResizeObserverCallback) {}
    observe(target: Element) {
      this.report(
        [
          {
            target,
            contentRect: { width: 1200 },
          } as unknown as ResizeObserverEntry,
        ],
        this,
      );
    }
    disconnect() {}
    unobserve() {}
  }
  vi.stubGlobal("ResizeObserver", Observer);
  const sent = serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [
        { id: "interfaces", type: "interfaces", x: 0, y: 0, w: 4, h: 650 },
        { id: "memory", x: 4, y: 0, w: 1 },
      ],
      layouts: {
        "12": { interfaces: { id: "interfaces", x: 0, y: 0, w: 4, h: 650 } },
      },
    },
  });
  render(<WidgetManager registry={registry} />);
  await screen.findByRole("region", { name: "Memory" });
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(screen.getByRole("button", { name: "→: Memory" }));
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(saved(sent)).toHaveLength(1));
  const body = saved(sent)[0] as {
    widgets: Array<Record<string, unknown>>;
    layouts: Record<string, Record<string, Record<string, number>>>;
  };
  // Stock caps Interfaces at its saved height: ferrowall's "Failed to load widget" box
  // mustn't become it.
  expect(body.widgets[0]).toMatchObject({ id: "interfaces", h: 650 });
  expect(body.layouts["12"]?.interfaces?.h).toBe(650);
});

/** The grid measured `width` px wide and each widget `height` px tall, as in a browser. */
function measured(width: number, height: number) {
  class Observer {
    constructor(private readonly report: ResizeObserverCallback) {}
    observe(target: Element) {
      this.report(
        [{ target, contentRect: { width } } as unknown as ResizeObserverEntry],
        this,
      );
    }
    disconnect() {}
    unobserve() {}
  }
  vi.stubGlobal("ResizeObserver", Observer);
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
    height,
    width,
  } as DOMRect);
}

test("a capped widget is placed at its cap", async () => {
  measured(1200, 900);
  serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [
        { id: "memory", x: 0, y: 0, w: 4 },
        { id: "disk", x: 0, y: 1, w: 4 },
      ],
    },
  });
  render(
    <WidgetManager
      registry={{
        "Memory.js": { component: Fake, maxHeight: 650 },
        "Disk.js": { component: Fake },
      }}
    />,
  );
  const disk = await screen.findByRole("region", { name: "Disk" });
  // 650 and the gap between widgets.
  await waitFor(() => expect(disk.parentElement?.dataset.y).toBe("660"));
});

test("options built from an answer", async () => {
  const sent = stubFetch(({ url }) => {
    if (url === `${API}get_dashboard`)
      return new Response(
        JSON.stringify({
          modules: DASHBOARD.modules,
          dashboard: {
            options: [],
            widgets: [{ id: "healthgraph", x: 0, y: 0, w: 4 }],
          },
        }),
        { status: 200 },
      );
    if (url === "/api/o")
      return new Response(
        JSON.stringify({ rows: [{ id: "cpu" }, { id: "memory" }] }),
        { status: 200 },
      );
    return new Response("{}", { status: 200 });
  });
  render(
    <WidgetManager
      registry={{
        "HealthGraph.js": {
          component: Fake,
          optionsFrom: "/api/o",
          options: (_, answer) => {
            const rows = (
              answer as { rows?: Array<{ id: string }> } | undefined
            )?.rows;
            return {
              graphs: {
                type: "select_multiple",
                title: "Graphs",
                options: (rows ?? []).map(({ id }) => ({
                  value: id,
                  label: `graph ${id}`,
                })),
                default: [],
              },
            };
          },
        },
      }}
    />,
  );
  await screen.findByRole("region", { name: "Health Graph" });
  expect(sent.some(({ url }) => url === "/api/o")).toBe(false);
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(
    screen.getByRole("button", { name: "Options: Health Graph" }),
  );
  const dialog = await screen.findByRole("dialog");
  // The dialog fades in: present, not yet visible.
  expect(
    await within(dialog).findByRole("checkbox", { name: "graph memory" }),
  ).toBeInTheDocument();
  expect(
    within(dialog).getByRole("checkbox", { name: "graph cpu" }),
  ).toBeInTheDocument();
  expect(sent.filter(({ url }) => url === "/api/o")).toHaveLength(1);
});

function Sized({ width, columns }: WidgetProps) {
  return <span>{`width ${width} columns ${columns}`}</span>;
}

test("a widget is told its width", async () => {
  measured(1200, 100);
  serve({
    modules: DASHBOARD.modules,
    dashboard: { options: [], widgets: [{ id: "memory", x: 0, y: 0, w: 4 }] },
  });
  render(<WidgetManager registry={{ "Memory.js": { component: Sized } }} />);
  expect(await screen.findByText("width 400 columns 12")).toBeVisible();
});

test("a dependent option follows its parent", async () => {
  serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [
        {
          id: "healthgraph",
          x: 0,
          y: 0,
          w: 4,
          widget: { category: "system", subject: "memory" },
        },
      ],
    },
  });
  const subjects = {
    system: [
      { value: "cpu", label: "CPU" },
      { value: "memory", label: "Memory" },
    ],
    packets: [
      { value: "lan", label: "LAN" },
      { value: "wan", label: "WAN" },
    ],
  };
  render(
    <WidgetManager
      registry={{
        "HealthGraph.js": {
          component: Fake,
          options: () => ({
            category: {
              type: "select",
              title: "Category",
              options: [
                { value: "system", label: "System" },
                { value: "packets", label: "Packets" },
              ],
              default: "system",
            },
            subject: {
              type: "select",
              title: "Subject",
              options: subjects.system,
              optionsByValue: subjects,
              dependsOn: "category",
              default: "cpu",
            },
          }),
        },
      }}
    />,
  );
  await screen.findByRole("region", { name: "Health Graph" });
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(
    screen.getByRole("button", { name: "Options: Health Graph" }),
  );
  const dialog = await screen.findByRole("dialog");
  const subject = () =>
    within(dialog).getByRole<HTMLSelectElement>("combobox", {
      name: "Subject",
    });
  // The saved subject is still a choice: kept.
  expect(subject().value).toBe("memory");
  await userEvent.selectOptions(
    within(dialog).getByRole("combobox", { name: "Category" }),
    "packets",
  );
  expect([...subject().options].map((option) => option.value)).toEqual([
    "lan",
    "wan",
  ]);
  expect(subject().value).toBe("lan");
});

test("options from several answers", async () => {
  const given: unknown[] = [];
  stubFetch(({ url }) => {
    if (url === `${API}get_dashboard`)
      return new Response(
        JSON.stringify({
          modules: DASHBOARD.modules,
          dashboard: {
            options: [],
            widgets: [{ id: "healthgraph", x: 0, y: 0, w: 4 }],
          },
        }),
        { status: 200 },
      );
    if (url === "/api/a") return new Response('{"a":1}', { status: 200 });
    if (url === "/api/b") return new Response('{"b":2}', { status: 200 });
    return new Response("{}", { status: 200 });
  });
  render(
    <WidgetManager
      registry={{
        "HealthGraph.js": {
          component: Fake,
          optionsFrom: ["/api/a", "/api/b"],
          options: (_, answer) => {
            given.push(answer);
            return { note: { type: "text", title: "Note", default: "" } };
          },
        },
      }}
    />,
  );
  await screen.findByRole("region", { name: "Health Graph" });
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(
    screen.getByRole("button", { name: "Options: Health Graph" }),
  );
  await screen.findByRole("dialog");
  expect(given).toContainEqual([{ a: 1 }, { b: 2 }]);
});

function Retitling({ onTitle }: WidgetProps) {
  return (
    <>
      <button
        type="button"
        onClick={() => onTitle("Health Graph: System — cpu")}
      >
        retitle
      </button>
      <button type="button" onClick={() => onTitle(undefined)}>
        untitle
      </button>
    </>
  );
}

test("a widget can retitle its frame", async () => {
  serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [{ id: "healthgraph", x: 0, y: 0, w: 4 }],
    },
  });
  render(
    <WidgetManager registry={{ "HealthGraph.js": { component: Retitling } }} />,
  );
  await screen.findByRole("region", { name: "Health Graph" });
  await userEvent.click(screen.getByRole("button", { name: "retitle" }));
  expect(
    screen.getByRole("region", { name: "Health Graph: System — cpu" }),
  ).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "untitle" }));
  expect(screen.getByRole("region", { name: "Health Graph" })).toBeVisible();
});

test("a capped widget is capped at its saved height", async () => {
  measured(1200, 900);
  serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [
        { id: "memory", x: 0, y: 0, w: 4, h: 300 },
        { id: "disk", x: 0, y: 1, w: 4 },
      ],
    },
  });
  render(
    <WidgetManager
      registry={{
        "Memory.js": { component: Fake, maxHeight: 650 },
        "Disk.js": { component: Fake },
      }}
    />,
  );
  const disk = await screen.findByRole("region", { name: "Disk" });
  // createGridItem(): the saved height is the cap, then the 10 px gap.
  await waitFor(() => expect(disk.parentElement?.dataset.y).toBe("310"));
});

test("a new widget takes its type's width", async () => {
  serve({
    modules: DASHBOARD.modules,
    dashboard: { options: [], widgets: [{ id: "memory", x: 0, y: 0, w: 2 }] },
  });
  render(
    <WidgetManager
      registry={{
        "Memory.js": { component: Fake },
        "HealthGraph.js": { component: Fake, w: 4, minW: 3 },
      }}
    />,
  );
  await screen.findByRole("region", { name: "Memory" });
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(screen.getByRole("button", { name: "Add Widget" }));
  const dialog = screen.getByRole("dialog");
  await userEvent.click(within(dialog).getByLabelText("Health Graph"));
  await userEvent.click(within(dialog).getByRole("button", { name: "Add" }));
  const added = await screen.findByRole("region", { name: "Health Graph" });
  expect(added.parentElement?.dataset.w).toBe("4");
});

test("a capped widget's box is no taller than its place", async () => {
  measured(1200, 900);
  serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [
        { id: "memory", x: 0, y: 0, w: 4, h: 120 },
        { id: "disk", x: 0, y: 1, w: 4 },
        { id: "swap", x: 4, y: 0, w: 4, h: 0 },
      ],
    },
  });
  render(
    <WidgetManager
      registry={{
        "Memory.js": { component: Fake, maxHeight: 650 },
        "Disk.js": { component: Fake },
        "Swap.js": { component: Fake, maxHeight: 650 },
      }}
    />,
  );
  const memory = await screen.findByRole("region", { name: "Memory" });
  await waitFor(() =>
    expect(
      screen.getByRole("region", { name: "Disk" }).parentElement?.dataset.y,
    ).toBe("130"),
  );
  expect(memory.parentElement).toHaveStyle({ maxHeight: "120px" });
  // A saved height of 0 is no cap: the type's own.
  expect(
    screen.getByRole("region", { name: "Swap" }).parentElement,
  ).toHaveStyle({ maxHeight: "650px" });
});

test("a save keeps a capped widget's cap, not its drawn height", async () => {
  measured(1200, 120);
  const sent = serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [
        { id: "memory", x: 0, y: 0, w: 4 },
        { id: "disk", x: 4, y: 0, w: 4, h: 300 },
        { id: "swap", x: 8, y: 0, w: 2 },
      ],
    },
  });
  render(
    <WidgetManager
      registry={{
        "Memory.js": { component: Fake, maxHeight: 650 },
        "Disk.js": { component: Fake, maxHeight: 650 },
        "Swap.js": { component: Fake },
      }}
    />,
  );
  await screen.findByRole("region", { name: "Memory" });
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(screen.getByRole("button", { name: "→: Swap" }));
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(saved(sent)).toHaveLength(1));
  const body = saved(sent)[0] as { widgets: Array<Record<string, unknown>> };
  const height = (id: string) => body.widgets.find((one) => one.id === id)?.h;
  // Drawn 120 px tall, but saving that would cap them there for good.
  expect(height("memory")).toBe(650);
  expect(height("disk")).toBe(300);
  expect(height("swap")).toBe(120);
});

test("the dialog opens on a saved option that's gone as its first choice", async () => {
  const sent = serve({
    modules: DASHBOARD.modules,
    dashboard: {
      options: [],
      widgets: [
        {
          id: "healthgraph",
          x: 0,
          y: 0,
          w: 4,
          widget: { category: "quality", subject: "gw1" },
        },
      ],
    },
  });
  const subjects = {
    system: [
      { value: "cpu", label: "CPU" },
      { value: "memory", label: "Memory" },
    ],
  };
  render(
    <WidgetManager
      registry={{
        "HealthGraph.js": {
          component: Fake,
          options: () => ({
            subject: {
              type: "select",
              title: "Subject",
              options: subjects.system,
              optionsByValue: subjects,
              dependsOn: "category",
              default: "cpu",
            },
            category: {
              type: "select",
              title: "Category",
              options: [{ value: "system", label: "System" }],
              default: "system",
            },
          }),
        },
      }}
    />,
  );
  await screen.findByRole("region", { name: "Health Graph" });
  await userEvent.click(screen.getByRole("button", { name: "Edit Dashboard" }));
  await userEvent.click(
    screen.getByRole("button", { name: "Options: Health Graph" }),
  );
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getByRole<HTMLSelectElement>("combobox", { name: "Subject" })
      .value,
  ).toBe("cpu");
  await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(saved(sent)).toHaveLength(1));
  const body = saved(sent)[0] as { widgets: Array<Record<string, unknown>> };
  expect(body.widgets[0]?.widget).toEqual({
    category: "system",
    subject: "cpu",
  });
});
