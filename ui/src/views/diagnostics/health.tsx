// views/OPNsense/Diagnostics/health.volt with www/js/opnsense_health.js (HealthGraph):
// Reporting: Health. Health charts one RRD report (`systemhealth/get_rrd_list`, then
// `get_system_health/<item>-<topic>/<granularity>`): a category and a subject (an
// interface by its description), the granularity, stacked and logarithmic, a dragged
// zoom with Reset zoom, and Export as CSV; each choice asks the report again, as
// HealthGraph.update() does. With no reports it says so. Settings is the `systemhealth`
// form (Apply saves, then `reconfigure`), the collected reports (searched, each one
// deletable) and Reset RRD data.
import CloudDownloadIcon from "@mui/icons-material/CloudDownload";
import DeleteIcon from "@mui/icons-material/Delete";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControl from "@mui/material/FormControl";
import FormControlLabel from "@mui/material/FormControlLabel";
import IconButton from "@mui/material/IconButton";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import List from "@mui/material/List";
import ListItem from "@mui/material/ListItem";
import ListItemText from "@mui/material/ListItemText";
import NativeSelect from "@mui/material/NativeSelect";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import TextField from "@mui/material/TextField";
import Tooltip from "@mui/material/Tooltip";
import Typography from "@mui/material/Typography";
import { useEffect, useId, useRef, useState } from "react";
import { call } from "../../api";
import { TimeChart, type Series } from "../../charts/TimeChart";
import { ModelForm } from "../../forms/ModelForm";
import { useForm } from "../../forms/useForm";
import { useTranslations } from "../../i18n";

const API = "/api/diagnostics/systemhealth/";

/** `get_rrd_list`'s answer. */
interface ReportList {
  data: Record<string, string[]> | never[];
  files: Array<{ key: string; filename: string }>;
  interfaces: Record<string, { descr: string }> | never[];
}

/** `get_system_health`'s answer: one archive and its listing's metadata. */
export interface HealthAnswer {
  set:
    | {
        count: number;
        step_size: number;
        data: Array<{ key: string; values: Array<[number, number | null]> }>;
      }
    | never[];
  title: string;
  "y-axis_label": string;
  axis_formats: Record<string, string> | never[];
  axis_labels: Record<string, string> | never[];
  field_axes: Record<string, string> | never[];
  field_scales: Record<string, string> | never[];
  field_units: Record<string, string> | never[];
  tooltip_formats: Record<string, string> | never[];
}

/** An answer's map (PHP sends an empty one as `[]`). */
function map(value: Record<string, string> | never[] | undefined) {
  return value && !Array.isArray(value) ? value : {};
}

/** `_formatData()`: a series per dataset, its values scaled (`field_scales`), on its axis
 * (`field_axes`), with its unit and its axis's tooltip format; on a log scale a value of
 * 0 or less is left out. */
export function healthSeries(
  answer: HealthAnswer,
  logarithmic: boolean,
): Series[] {
  const set = Array.isArray(answer.set) ? undefined : answer.set;
  const axes = map(answer.field_axes);
  const scales = map(answer.field_scales);
  const units = map(answer.field_units);
  const formats = map(answer.tooltip_formats);
  return (set?.data ?? []).map((item) => {
    const scale = Number(scales[item.key] || 1);
    const axis = axes[item.key] === "y1" ? "y1" : "y";
    const series: Series = {
      label: item.key,
      axis,
      points: item.values.map(([x, value]) => {
        let y = value === null ? null : value * scale;
        if (logarithmic && y !== null && y <= 0) y = null;
        return { x, y };
      }),
    };
    if (units[item.key]) series.unit = units[item.key];
    if (formats[axis] === "metric") series.format = "metric";
    return series;
  });
}

/** `_getMinRange()`: the narrowest zoom for an archive's step (both in ms). */
export function minRange(step: number): number {
  const minute = 60_000;
  const hour = 60 * minute;
  const day = 24 * hour;
  if (step <= minute) return 5 * minute;
  if (step <= 5 * minute) return 30 * minute;
  if (step <= hour) return 6 * hour;
  if (step <= day) return 7 * day;
  return 30 * day;
}

const capitalised = (text: string) =>
  text ? text[0]?.toUpperCase() + text.slice(1) : text;

export function DiagnosticsHealth() {
  const t = useTranslations();
  const form = useForm("OPNsense", "Diagnostics", "systemhealth");
  const [tab, setTab] = useState<"graph" | "settings">("graph");
  const [reload, setReload] = useState(0);
  const [list, setList] = useState<ReportList | null | undefined>();
  const [listing, setListing] = useState(false);
  const [resetting, setResetting] = useState(false);
  const [failure, setFailure] = useState<string>();
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  useEffect(() => {
    call<ReportList>("GET", `${API}get_rrd_list`).then(
      (answer) => {
        if (alive.current) setList(answer);
      },
      () => {
        if (alive.current) setList(null);
      },
    );
  }, [reload]);
  const del = async (path: string) => {
    try {
      await call<unknown>("POST", `${API}${path}`, {});
      if (alive.current) setReload((count) => count + 1);
    } catch {
      if (alive.current) setFailure(t("failed to flush RRD data"));
    }
  };
  const data = list && !Array.isArray(list.data) ? list.data : {};
  const empty = list === null || (list && Object.keys(data).length === 0);
  return (
    <Stack spacing={2}>
      <Tabs value={tab} onChange={(_, next: typeof tab) => setTab(next)}>
        <Tab value="graph" label={t("Health")} />
        <Tab value="settings" label={t("Settings")} />
      </Tabs>
      {failure && <Alert severity="error">{failure}</Alert>}
      {tab === "graph" &&
        (list === undefined ? (
          <LinearProgress />
        ) : empty || !list ? (
          <Alert severity="warning">{t("No local data available.")}</Alert>
        ) : (
          <Graph key={reload} list={list} />
        ))}
      <Box hidden={tab !== "settings"}>
        <Stack spacing={2}>
          {form instanceof Error ? (
            <Alert severity="error">{form.message}</Alert>
          ) : form ? (
            <ModelForm
              form={form}
              get={`${API}get`}
              set={`${API}set`}
              apply={`${API}reconfigure`}
            />
          ) : (
            <LinearProgress />
          )}
          <Stack direction="row" spacing={1}>
            <Button
              variant="outlined"
              disabled={!list}
              onClick={() => setListing(true)}
            >
              {t("Show collected reports")}
            </Button>
            <Button variant="outlined" onClick={() => setResetting(true)}>
              {t("Reset RRD data")}
            </Button>
          </Stack>
        </Stack>
      </Box>
      {listing && list && (
        <Reports
          files={list.files}
          onDelete={(filename) => void del(`del_rrd/${filename}`)}
          onClose={() => setListing(false)}
        />
      )}
      <Dialog open={resetting} onClose={() => setResetting(false)}>
        <DialogContent>
          {t(
            "Do you really want to reset the RRD graphs? This will erase all graph data.",
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setResetting(false)}>{t("Cancel")}</Button>
          <Button
            color="error"
            onClick={() => {
              setResetting(false);
              void del("del_rrd");
            }}
          >
            {t("Yes")}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}

/** The Collected Reports dialog: each report by its key, searched, with its delete. */
function Reports({
  files,
  onDelete,
  onClose,
}: {
  files: ReportList["files"];
  onDelete: (filename: string) => void;
  onClose: () => void;
}) {
  const t = useTranslations();
  const titleId = useId();
  const [search, setSearch] = useState("");
  const [gone, setGone] = useState<string[]>([]);
  const query = search.toLowerCase();
  const shown = files.filter(
    (file) =>
      !gone.includes(file.filename) && file.key.toLowerCase().includes(query),
  );
  return (
    <Dialog open onClose={onClose} aria-labelledby={titleId} fullWidth>
      <DialogTitle id={titleId}>{t("Collected Reports")}</DialogTitle>
      <DialogContent>
        <TextField
          fullWidth
          size="small"
          placeholder={t("Search...")}
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
        <List dense>
          {shown.map((file) => (
            <ListItem key={file.filename}>
              <Tooltip title={t("Delete report")}>
                <IconButton
                  size="small"
                  color="error"
                  aria-label={t("Delete report")}
                  onClick={() => {
                    setGone((before) => [...before, file.filename]);
                    onDelete(file.filename);
                  }}
                >
                  <DeleteIcon fontSize="small" />
                </IconButton>
              </Tooltip>
              <ListItemText primary={file.key} sx={{ ml: 1 }} />
            </ListItem>
          ))}
        </List>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t("Close")}</Button>
      </DialogActions>
    </Dialog>
  );
}

/** The Health tab over a non-empty report list. */
function Graph({ list }: { list: ReportList }) {
  const t = useTranslations();
  const id = useId();
  const data = Array.isArray(list.data) ? {} : list.data;
  const interfaces = Array.isArray(list.interfaces) ? {} : list.interfaces;
  const categories = Object.keys(data);
  const [category, setCategory] = useState(categories[0] ?? "");
  const [subject, setSubject] = useState(data[categories[0] ?? ""]?.[0] ?? "");
  const [detail, setDetail] = useState("0");
  const [stacked, setStacked] = useState(false);
  const [logarithmic, setLogarithmic] = useState(false);
  const [range, setRange] = useState<[number, number] | null>(null);
  const [answer, setAnswer] = useState<HealthAnswer>();
  // The request last answered: loading until it is the current one.
  const [answered, setAnswered] = useState<string>();
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  const system = `${subject}-${category}`;
  const asked = `${system}/${detail}/${stacked}/${logarithmic}`;
  useEffect(() => {
    // Only this choice's answer counts: one for an earlier choice may come last.
    let current = true;
    call<HealthAnswer>(
      "GET",
      `${API}get_system_health/${system}/${detail}`,
    ).then(
      (found) => {
        if (!current || !alive.current) return;
        setAnswer(found);
        setRange(null);
        setAnswered(asked);
      },
      () => {
        if (current && alive.current) setAnswered(asked);
      },
    );
    return () => {
      current = false;
    };
  }, [asked, system, detail]);
  const loading = answered !== asked;
  const choose = (next: string, nextCategory = category) => {
    setLogarithmic(false);
    setCategory(nextCategory);
    setSubject(next);
  };
  const select = (
    name: string,
    value: string,
    onChange: (value: string) => void,
    options: Array<[string, string]>,
  ) => (
    <FormControl size="small" sx={{ minWidth: 180 }}>
      <InputLabel variant="standard" htmlFor={`${id}-${name}`}>
        {name}
      </InputLabel>
      <NativeSelect
        id={`${id}-${name}`}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      >
        {options.map(([option, text]) => (
          <option key={option} value={option}>
            {text}
          </option>
        ))}
      </NativeSelect>
    </FormControl>
  );
  const set = answer && !Array.isArray(answer.set) ? answer.set : undefined;
  const labels = answer ? map(answer.axis_labels) : {};
  const axisLabel = (text: string) =>
    logarithmic ? `${text} (logarithmic scale)` : text;
  const granularity = (text: string, count: string) =>
    t(text).replace("%d", count);
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={2}>
        <Stack
          direction="row"
          spacing={2}
          sx={{ flexWrap: "wrap", alignItems: "flex-end", rowGap: 2 }}
        >
          <Button variant="contained" onClick={() => setRange(null)}>
            {t("Reset zoom")}
          </Button>
          {select(
            t("Category"),
            category,
            (next) => choose(data[next]?.[0] ?? "", next),
            categories.map((name) => [name, capitalised(name)]),
          )}
          {select(
            t("Subject"),
            subject,
            (next) => choose(next),
            (data[category] ?? []).map((name) => [
              name,
              interfaces[name]?.descr ?? name,
            ]),
          )}
          {select(t("Granularity"), detail, setDetail, [
            ["0", granularity("%d minute (Default)", "1")],
            ["1", granularity("%d minutes", "5")],
            ["2", granularity("%d hour", "1")],
            ["3", granularity("%d hours", "24")],
          ])}
          <FormControlLabel
            control={
              <Checkbox
                checked={stacked}
                onChange={(event) => setStacked(event.target.checked)}
              />
            }
            label={t("Stacked")}
          />
          <FormControlLabel
            control={
              <Checkbox
                checked={logarithmic}
                onChange={(event) => setLogarithmic(event.target.checked)}
              />
            }
            label={t("Logarithmic")}
          />
          <Tooltip title={t("Export current selection as CSV")}>
            <Button
              variant="outlined"
              onClick={() =>
                window.open(`${API}export_as_csv/${system}/${detail}`)
              }
            >
              <CloudDownloadIcon />
            </Button>
          </Tooltip>
        </Stack>
        {loading && <LinearProgress />}
        {answer && (
          <>
            <Typography
              variant="h6"
              component="h2"
              sx={{ textAlign: "center" }}
            >
              {answer.title}
            </Typography>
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
          </>
        )}
      </Stack>
    </Paper>
  );
}
