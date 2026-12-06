// The dashboard widget's contract and frame, after opnsense_widgets.js's WidgetView and
// BaseWidget.js: a widget is a component given its options, its translations and a tick
// (counted up every `tickTimeout` seconds, the first at once); it reads its endpoints with
// `useWidgetData()`, whose failure shows stock's "Failed to load widget" until a tick
// succeeds. The frame is the panel: the title (its translations' `title`), the link to the
// widget's page when not editing, and in edit mode the controls (options, duplicate,
// remove, and ferrowall's move and width buttons in place of gridstack's dragging).
import ArrowDownwardIcon from "@mui/icons-material/ArrowDownward";
import ArrowUpwardIcon from "@mui/icons-material/ArrowUpward";
import ChevronLeftIcon from "@mui/icons-material/ChevronLeft";
import ChevronRightIcon from "@mui/icons-material/ChevronRight";
import CloseIcon from "@mui/icons-material/Close";
import ContentCopyIcon from "@mui/icons-material/ContentCopy";
import EditIcon from "@mui/icons-material/Edit";
import ErrorOutlineIcon from "@mui/icons-material/ErrorOutlineOutlined";
import OpenInNewIcon from "@mui/icons-material/OpenInNew";
import UnfoldLessIcon from "@mui/icons-material/UnfoldLess";
import UnfoldMoreIcon from "@mui/icons-material/UnfoldMore";
import Box from "@mui/material/Box";
import Divider from "@mui/material/Divider";
import IconButton from "@mui/material/IconButton";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import {
  Component,
  createContext,
  useContext,
  useEffect,
  useState,
  type ComponentType,
  type ReactNode,
} from "react";
import { call } from "../api";
import { useTranslations } from "../i18n";

/** What a widget is given. */
export interface WidgetProps {
  /** Its options (`widget` in the saved layout), with each option's default. */
  config: Record<string, unknown>;
  /** Its metadata's translations. */
  translations: Record<string, string>;
  /** Counts up every `tickTimeout` seconds, from 0 at once. */
  tick: number;
  /** Its width in the grid's columns (Disk draws more from three). */
  w: number;
  /** New options, as the options dialog saves them. */
  onConfig: (config: Record<string, unknown>) => void;
}

/** One field of a widget's options dialog (`getWidgetOptions()`). */
export interface WidgetOption {
  type: "select" | "select_multiple" | "text" | "textarea" | "checkbox";
  title?: string;
  default?: unknown;
  options?: Array<{ value: string; label: string }>;
  placeholder?: string;
  maxlength?: number;
}

/** A kind of widget, by its module file (`Memory.js`). */
export interface WidgetType {
  component: ComponentType<WidgetProps>;
  /** Seconds between ticks, as the widget's `tickTimeout` (BaseWidget's 10). */
  tickTimeout?: number;
  /** Its options dialog's fields. */
  options?: (
    translations: Record<string, string>,
  ) => Record<string, WidgetOption>;
  /** The narrowest it may be: 1 for a gauge, else 2 (createGridItem's `minW`). */
  minW?: number;
  /** Whether the title shows outside edit mode (`isTitleVisible()`). */
  titleVisible?: boolean;
  /** The options dialog's title (`dialogTitle`; stock's "Options" otherwise). */
  dialogTitle?: (translations: Record<string, string>) => string;
}

/** `getWidgetConfig()`: each option's saved value, or its default when the saved one is
 * missing, empty, or (for several choices) names none of the choices. */
export function withDefaults(
  saved: Record<string, unknown>,
  options: Record<string, WidgetOption>,
): Record<string, unknown> {
  const config: Record<string, unknown> = {};
  for (const [key, option] of Object.entries(options)) {
    const value = saved[key];
    const empty =
      value === null ||
      value === undefined ||
      (Array.isArray(value) && value.length === 0) ||
      (typeof value === "object" &&
        !Array.isArray(value) &&
        Object.keys(value).length === 0) ||
      (typeof value === "string" && value.length === 0);
    if (empty) {
      config[key] = option.default;
    } else if (option.type === "select_multiple") {
      const choices = (option.options ?? []).map((choice) => choice.value);
      const listed = Array.isArray(value) ? (value as unknown[]) : [];
      config[key] = listed.some((item) => choices.includes(String(item)))
        ? value
        : option.default;
    } else {
      config[key] = value;
    }
  }
  return config;
}

interface Status {
  failed: (failed: boolean) => void;
}

const WidgetStatus = createContext<Status>({ failed: () => undefined });

/** `path` asked (GET) on every tick; its answer, the last one kept while the next is on its
 * way. A failure shows the frame's "Failed to load widget" until a tick succeeds; an
 * answer that comes after the widget has gone, or after a newer tick, is dropped. */
export function useWidgetData<T>(path: string, tick: number): T | undefined {
  const { failed } = useContext(WidgetStatus);
  const [data, setData] = useState<T>();
  useEffect(() => {
    let current = true;
    call<T>("GET", path).then(
      (found) => {
        if (!current) return;
        setData(found);
        failed(false);
      },
      () => {
        if (current) failed(true);
      },
    );
    return () => {
      current = false;
    };
  }, [path, tick, failed]);
  return data;
}

class Guard extends Component<
  { children: ReactNode; fallback: ReactNode },
  { broken: boolean }
> {
  state = { broken: false };

  static getDerivedStateFromError() {
    return { broken: true };
  }

  render() {
    return this.state.broken ? this.props.fallback : this.props.children;
  }
}

/** Stock's error box: the icon and the message, the widget's content hidden. */
export function Failed() {
  const t = useTranslations();
  return (
    <Stack sx={{ alignItems: "center", py: 2 }} role="alert">
      <ErrorOutlineIcon color="error" />
      <Typography variant="body2">{t("Failed to load widget")}</Typography>
    </Stack>
  );
}

/** The controls edit mode shows on a widget. */
export interface FrameControls {
  onRemove: () => void;
  onOptions?: () => void;
  onDuplicate?: () => void;
  onMove: (direction: "left" | "right" | "up" | "down") => void;
  onWidth: (change: -1 | 1) => void;
}

export function WidgetFrame({
  title,
  link,
  editing,
  titleVisible = true,
  controls,
  children,
}: {
  title: string;
  link: string;
  editing: boolean;
  titleVisible?: boolean;
  controls: FrameControls;
  /** The widget, or nothing for a module ferrowall doesn't draw. */
  children?: ReactNode;
}) {
  const t = useTranslations();
  const [failed, setFailed] = useState(false);
  const button = (label: string, icon: ReactNode, onClick: () => void) => (
    <IconButton size="small" aria-label={label} title={label} onClick={onClick}>
      {icon}
    </IconButton>
  );
  const named = (what: string) => `${what}: ${title}`;
  return (
    <Paper
      component="section"
      aria-label={title}
      variant="outlined"
      sx={{ height: "100%", overflow: "auto", p: 1 }}
    >
      {(titleVisible || editing) && (
        <>
          <Stack direction="row" sx={{ alignItems: "center", minHeight: 32 }}>
            <Typography
              component="h2"
              sx={{ fontWeight: 600, flexGrow: 1, fontSize: "1rem" }}
              noWrap
            >
              {title}
            </Typography>
            {!editing && link !== "" && (
              <IconButton
                size="small"
                component="a"
                href={link}
                target="_blank"
                rel="noopener"
                aria-label={named(t("Open"))}
              >
                <OpenInNewIcon fontSize="inherit" />
              </IconButton>
            )}
            {editing && (
              <Stack direction="row" sx={{ flexWrap: "wrap" }}>
                {button(
                  named("←"),
                  <ChevronLeftIcon fontSize="inherit" />,
                  () => controls.onMove("left"),
                )}
                {button(
                  named("→"),
                  <ChevronRightIcon fontSize="inherit" />,
                  () => controls.onMove("right"),
                )}
                {button(
                  named("↑"),
                  <ArrowUpwardIcon fontSize="inherit" />,
                  () => controls.onMove("up"),
                )}
                {button(
                  named("↓"),
                  <ArrowDownwardIcon fontSize="inherit" />,
                  () => controls.onMove("down"),
                )}
                {button(
                  named("−"),
                  <UnfoldLessIcon
                    fontSize="inherit"
                    sx={{ transform: "rotate(90deg)" }}
                  />,
                  () => controls.onWidth(-1),
                )}
                {button(
                  named("+"),
                  <UnfoldMoreIcon
                    fontSize="inherit"
                    sx={{ transform: "rotate(90deg)" }}
                  />,
                  () => controls.onWidth(1),
                )}
                {controls.onOptions &&
                  button(
                    named(t("Options")),
                    <EditIcon fontSize="inherit" />,
                    controls.onOptions,
                  )}
                {controls.onDuplicate &&
                  button(
                    named(t("Duplicate widget")),
                    <ContentCopyIcon fontSize="inherit" />,
                    controls.onDuplicate,
                  )}
                {button(
                  named(t("Remove")),
                  <CloseIcon fontSize="inherit" />,
                  controls.onRemove,
                )}
              </Stack>
            )}
          </Stack>
          <Divider sx={{ mb: 1 }} />
        </>
      )}
      {children === undefined ? (
        <Failed />
      ) : (
        <Guard fallback={<Failed />}>
          <WidgetStatus.Provider value={{ failed: setFailed }}>
            {failed && <Failed />}
            <Box hidden={failed}>{children}</Box>
          </WidgetStatus.Provider>
        </Guard>
      )}
    </Paper>
  );
}
