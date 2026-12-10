import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { HealthGraph } from "./HealthGraph";

afterEach(() => vi.unstubAllGlobals());

// The chart as its props: the zoom range and a way to drag one.
vi.mock("../../charts/TimeChart", async (importOriginal) => {
  const actual =
    await importOriginal<typeof import("../../charts/TimeChart")>();
  return {
    ...actual,
    TimeChart: ({
      title,
      stepped,
      stacked,
      logarithmic,
      zoom,
    }: {
      title: string;
      stepped?: boolean;
      stacked?: boolean;
      logarithmic: boolean;
      zoom?: {
        range: [number, number] | null;
        onRange: (range: [number, number]) => void;
      };
    }) => (
      <div
        role="img"
        aria-label={title}
        data-stepped={String(stepped)}
        data-stacked={String(stacked)}
        data-logarithmic={String(logarithmic)}
        data-range={zoom?.range ? zoom.range.join("-") : "none"}
      >
        <button type="button" onClick={() => zoom?.onRange([1, 2])}>
          drag
        </button>
      </div>
    ),
  };
});

const API = "/api/diagnostics/systemhealth/";
const LIST = JSON.parse(
  recording("diagnostics_systemhealth_rrd_list").body,
) as unknown;
const GRAPH = JSON.parse(recording("diagnostics_systemhealth_lab_0").body) as {
  title: string;
};
// The chart's accessible name, its spaces run together as names are.
const NAME = GRAPH.title.replace(/\s+/g, " ");
const TRANSLATIONS = {
  title: "Health Graph",
  category: "Category",
  subject: "Subject",
  granularity: "Granularity",
  stacked: "Stacked",
  logarithmic: "Logarithmic",
  minute: "1 minute (Default)",
  minutes5: "5 minutes",
  hour: "1 hour",
  hours24: "24 hours",
  resetzoom: "Reset zoom",
  export: "Export current selection as CSV",
};

function draw(config: Record<string, unknown> = {}, list: unknown = LIST) {
  const titles: Array<string | undefined> = [];
  const asked: string[] = [];
  const drawn = renderWidget(
    HealthGraph,
    {
      [`${API}get_rrd_list`]: list,
      ...Object.fromEntries(
        ["ipsec-packets/0", "mbuf-system/0", "lan-traffic/2"].map((path) => [
          `${API}get_system_health/${path}`,
          () => {
            asked.push(path);
            return GRAPH;
          },
        ]),
      ),
    },
    {
      translations: TRANSLATIONS,
      config,
      onTitle: (title) => titles.push(title),
    },
  );
  return { ...drawn, titles, asked };
}

test("the chosen graph, retitled", async () => {
  const opened = vi.fn();
  vi.stubGlobal("open", opened);
  const { titles, asked, redraw } = draw();
  const chart = await screen.findByRole("img", { name: NAME });
  expect(asked).toEqual(["ipsec-packets/0"]);
  expect(titles.at(-1)).toBe("Health Graph: Packets — ipsec");
  expect(chart).toHaveAttribute("data-stepped", "true");
  await userEvent.click(screen.getByRole("button", { name: "drag" }));
  expect(chart).toHaveAttribute("data-range", "1-2");
  // A tick keeps the zoom.
  redraw({ tick: 1 });
  await vi.waitFor(() => expect(asked).toHaveLength(2));
  expect(screen.getByRole("img", { name: NAME })).toHaveAttribute(
    "data-range",
    "1-2",
  );
  await userEvent.click(screen.getByRole("button", { name: "Reset zoom" }));
  expect(screen.getByRole("img", { name: NAME })).toHaveAttribute(
    "data-range",
    "none",
  );
  await userEvent.click(
    screen.getByRole("button", { name: "Export current selection as CSV" }),
  );
  expect(opened).toHaveBeenCalledWith(`${API}export_as_csv/ipsec-packets/0`);
  expect(HealthGraph.tickTimeout).toBe(60);
  expect(HealthGraph.minW).toBe(3);
  expect(HealthGraph.w).toBe(4);
  expect(HealthGraph.maxHeight).toBe(450);
  expect(HealthGraph.dialogTitle?.(TRANSLATIONS)).toBe("Health Graph");
});

test("a changed option resets the zoom", async () => {
  const { redraw } = draw({
    category: "traffic",
    subject: "lan",
    granularity: "2",
  });
  await screen.findByRole("img", { name: NAME });
  await userEvent.click(screen.getByRole("button", { name: "drag" }));
  redraw({
    config: {
      category: "traffic",
      subject: "lan",
      granularity: "2",
      stacked: true,
    },
  });
  const chart = await screen.findByRole("img", { name: NAME });
  expect(chart).toHaveAttribute("data-range", "none");
  expect(chart).toHaveAttribute("data-stacked", "true");
});

test("a saved graph that's gone falls back to the first", async () => {
  const gone = draw({ category: "nosuch", subject: "x" });
  await vi.waitFor(() => expect(gone.asked).toEqual(["ipsec-packets/0"]));
  gone.unmount();
  const subject = draw({ category: "system", subject: "gone" });
  await vi.waitFor(() => expect(subject.asked).toEqual(["mbuf-system/0"]));
  expect(subject.titles.at(-1)).toBe("Health Graph: System — mbuf");
});

test("no health data fails as stock's", async () => {
  draw({}, { data: [], files: [], interfaces: [] });
  expect(await screen.findByText("Failed to load widget")).toBeVisible();
});

test("the options", () => {
  const options = HealthGraph.options?.(TRANSLATIONS, LIST);
  expect(options?.category).toEqual({
    title: "Category",
    type: "select",
    options: [
      { value: "packets", label: "Packets" },
      { value: "services", label: "Services" },
      { value: "system", label: "System" },
      { value: "traffic", label: "Traffic" },
    ],
    default: "packets",
  });
  expect(options?.subject).toMatchObject({
    title: "Subject",
    type: "select",
    dependsOn: "category",
    default: "ipsec",
  });
  expect(options?.subject?.optionsByValue?.traffic).toEqual([
    { value: "ipsec", label: "ipsec" },
    { value: "lab", label: "lab" },
    { value: "lan", label: "lan" },
  ]);
  expect(options?.granularity).toEqual({
    title: "Granularity",
    type: "select",
    options: [
      { value: "0", label: "1 minute (Default)" },
      { value: "1", label: "5 minutes" },
      { value: "2", label: "1 hour" },
      { value: "3", label: "24 hours" },
    ],
    default: "0",
  });
  expect(options?.stacked).toEqual({
    title: "Stacked",
    type: "checkbox",
    default: false,
  });
  expect(options?.logarithmic).toEqual({
    title: "Logarithmic",
    type: "checkbox",
    default: false,
  });
});
