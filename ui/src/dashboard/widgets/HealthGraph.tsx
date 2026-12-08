// www/js/widgets/HealthGraph.js: one health graph (a category's subject at a granularity,
// stacked or logarithmic when chosen), every minute, the frame titled with what it shows.
// A saved category or subject that's gone falls back to the first (`_normalizeConfig()`);
// ticks keep the zoom, a changed option starts afresh. No health data fails, as stock's
// throws. Drawn as the Health page draws it (`healthSeries()` on a stepped chart).
import CloudDownloadIcon from "@mui/icons-material/CloudDownload";
import ZoomOutIcon from "@mui/icons-material/ZoomOut";
import Box from "@mui/material/Box";
import IconButton from "@mui/material/IconButton";
import Stack from "@mui/material/Stack";
import { useEffect, useState } from "react";
import { call } from "../../api";
import { TimeChart } from "../../charts/TimeChart";
import {
  healthSeries,
  minRange,
  type HealthAnswer,
} from "../../views/diagnostics/health";
import {
  useWidgetData,
  useWidgetLoad,
  type WidgetOption,
  type WidgetProps,
  type WidgetType,
} from "../Widget";

const API = "/api/diagnostics/systemhealth/";
const GRANULARITIES = ["0", "1", "2", "3"];

interface RrdList {
  data: Record<string, string[]>;
  interfaces?: Record<string, { descr?: string }> | never[];
}

const capitalise = (value: string) =>
  value ? value[0]?.toUpperCase() + value.slice(1) : "";

function categoriesOf(answer: unknown): RrdList | undefined {
  const list = answer as { data?: unknown; interfaces?: unknown } | undefined;
  if (!list?.data || Array.isArray(list.data) || typeof list.data !== "object")
    return undefined;
  if (Object.keys(list.data).length === 0) return undefined;
  return list as RrdList;
}

const descrOf = (list: RrdList, subject: string) =>
  (list.interfaces && !Array.isArray(list.interfaces)
    ? list.interfaces[subject]?.descr
    : undefined) ?? subject;

function options(
  translations: Record<string, string>,
  answer?: unknown,
): Record<string, WidgetOption> {
  const list = categoriesOf(answer);
  const categories = list ? Object.keys(list.data) : [];
  const subjects: Record<string, Array<{ value: string; label: string }>> = {};
  for (const category of categories)
    subjects[category] = (list?.data[category] ?? []).map((subject) => ({
      value: subject,
      label: list ? descrOf(list, subject) : subject,
    }));
  const first = categories[0] ?? "";
  return {
    category: {
      title: translations.category,
      type: "select",
      options: categories.map((value) => ({ value, label: capitalise(value) })),
      default: first,
    },
    subject: {
      title: translations.subject,
      type: "select",
      options: subjects[first] ?? [],
      optionsByValue: subjects,
      dependsOn: "category",
      default: subjects[first]?.[0]?.value,
    },
    granularity: {
      title: translations.granularity,
      type: "select",
      options: [
        { value: "0", label: translations.minute ?? "" },
        { value: "1", label: translations.minutes5 ?? "" },
        { value: "2", label: translations.hour ?? "" },
        { value: "3", label: translations.hours24 ?? "" },
      ],
      default: "0",
    },
    stacked: { title: translations.stacked, type: "checkbox", default: false },
    logarithmic: {
      title: translations.logarithmic,
      type: "checkbox",
      default: false,
    },
  };
}

function HealthGraphWidget(props: WidgetProps) {
  const list = useWidgetLoad(0, "rrd", async () => {
    const found = categoriesOf(
      await call<unknown>("GET", `${API}get_rrd_list`),
    );
    if (!found) throw new Error("No RRD data available");
    return found;
  });
  if (!list) return null;
  return <Normalised list={list} {...props} />;
}

function Normalised({
  list,
  config,
  translations,
  tick,
  onTitle,
}: WidgetProps & { list: RrdList }) {
  const categories = Object.keys(list.data);
  const category = categories.includes(String(config.category))
    ? String(config.category)
    : (categories[0] ?? "");
  const subjects = list.data[category] ?? [];
  const subject = subjects.includes(String(config.subject))
    ? String(config.subject)
    : (subjects[0] ?? "");
  const granularity = GRANULARITIES.includes(String(config.granularity))
    ? String(config.granularity)
    : "0";
  const stacked =
    config.stacked === true ||
    config.stacked === "true" ||
    config.stacked === "1";
  const logarithmic = config.logarithmic === true;
  const title = `${translations.title ?? ""}: ${capitalise(category)} — ${descrOf(list, subject)}`;
  useEffect(() => {
    onTitle(title);
  }, [title, onTitle]);
  const system = `${subject}-${category}`;
  return (
    <Graph
      key={`${system}/${granularity}/${stacked}/${logarithmic}`}
      system={system}
      granularity={granularity}
      stacked={stacked}
      logarithmic={logarithmic}
      tick={tick}
      translations={translations}
    />
  );
}

function Graph({
  system,
  granularity,
  stacked,
  logarithmic,
  tick,
  translations,
}: {
  system: string;
  granularity: string;
  stacked: boolean;
  logarithmic: boolean;
  tick: number;
  translations: Record<string, string>;
}) {
  const answer = useWidgetData<HealthAnswer>(
    `${API}get_system_health/${system}/${granularity}`,
    tick,
  );
  const [range, setRange] = useState<[number, number] | null>(null);
  const set = answer && !Array.isArray(answer.set) ? answer.set : undefined;
  const labels =
    answer && !Array.isArray(answer.axis_labels) ? answer.axis_labels : {};
  const axisLabel = (text: string) =>
    logarithmic ? `${text} (logarithmic scale)` : text;
  return (
    <Box sx={{ position: "relative", p: 0.5 }}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <IconButton
          size="small"
          aria-label={translations.resetzoom}
          title={translations.resetzoom}
          onClick={() => setRange(null)}
        >
          <ZoomOutIcon fontSize="inherit" />
        </IconButton>
        <IconButton
          size="small"
          aria-label={translations.export}
          title={translations.export}
          onClick={() =>
            window.open(`${API}export_as_csv/${system}/${granularity}`)
          }
        >
          <CloudDownloadIcon fontSize="inherit" />
        </IconButton>
      </Stack>
      {answer && (
        <TimeChart
          title={answer.title}
          series={healthSeries(answer, logarithmic)}
          logarithmic={logarithmic}
          stacked={stacked}
          stepped
          readout
          axisLabels={{
            y: axisLabel(labels.y || answer["y-axis_label"]),
            y1: axisLabel(labels.y1 || "y1"),
          }}
          zoom={{
            range,
            minRange: minRange((set?.step_size ?? 60) * 1000),
            onRange: setRange,
          }}
        />
      )}
    </Box>
  );
}

export const HealthGraph: WidgetType = {
  component: HealthGraphWidget,
  options,
  optionsFrom: `${API}get_rrd_list`,
  tickTimeout: 60,
  minW: 3,
  w: 4,
  maxHeight: 450,
  dialogTitle: (translations) => translations.title ?? "",
};
