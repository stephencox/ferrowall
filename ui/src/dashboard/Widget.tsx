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
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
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
  /** Its width in pixels: the grid's width × `w` / `columns` (stock's `onWidgetResize`). */
  width: number;
  /** The grid's columns: 1, 3 or 12. */
  columns: number;
  /** New options, as the options dialog saves them. */
  onConfig: (config: Record<string, unknown>) => void;
  /** A title for the frame in place of the metadata's (`callbacks.updateTitle`);
   * `undefined` puts the metadata's back. */
  onTitle: (title: string | undefined) => void;
}

/** One field of a widget's options dialog (`getWidgetOptions()`). */
export interface WidgetOption {
  type: "select" | "select_multiple" | "text" | "textarea" | "checkbox";
  title?: string;
  default?: unknown;
  options?: Array<{ value: string; label: string }>;
  placeholder?: string;
  maxlength?: number;
  /** The option whose value picks this one's choices (`dependsOn`)... */
  dependsOn?: string;
  /** ...from these, by that value (`optionsByValue`). */
  optionsByValue?: Record<string, Array<{ value: string; label: string }>>;
}

/** A kind of widget, by its module file (`Memory.js`). */
export interface WidgetType {
  component: ComponentType<WidgetProps>;
  /** Seconds between ticks, as the widget's `tickTimeout` (BaseWidget's 10). */
  tickTimeout?: number;
  /** Its options dialog's fields, built from `optionsFrom`'s answer when it has one. */
  options?: (
    translations: Record<string, string>,
    answer?: unknown,
  ) => Record<string, WidgetOption>;
  /** The path whose answer `options` is built from (`getWidgetOptions()` asking an
   * endpoint), or several, whose answers `options` gets as a list in order: the dialog asks
   * them when opened, and the widget is given its saved config as it is, to apply
   * `withDefaults()` with its own answers. */
  optionsFrom?: string | string[];
  /** The width a new one is added with (`getGridOptions().w`); the narrowest otherwise. */
  w?: number;
  /** Its tallest in pixels, its content scrolling past it (a numeric `sizeToContent`). */
  maxHeight?: number;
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
  /** A request of this tick begun; the function returned ends it. */
  begin: () => () => void;
}

const WidgetStatus = createContext<Status>({
  failed: () => undefined,
  begin: () => () => undefined,
});

const WidgetTick = createContext(0);

/** How long a widget's request may go unanswered: stock's 5 s timeout, tried four times. */
const REQUEST_TIMEOUT = 20_000;

/** The widget's tick: 0 at once, then one more `tickTimeout` seconds after each tick's
 * requests have all settled (`_runTick()` re-arms its timer once the tick is done). */
export function useTick(): number {
  return useContext(WidgetTick);
}

/** `path` asked (GET) on every tick; its answer, the last one kept while the next is on its
 * way. A failure shows the frame's "Failed to load widget" until a tick succeeds; an
 * answer that comes after the widget has gone, or after a newer tick, is dropped. */
export function useWidgetData<T>(path: string, tick: number): T | undefined {
  return useWidgetLoad(tick, path, (asked) => call<T>("GET", asked));
}

/** `load` run on every tick and whenever `key` changes (what it asks: a path, a body),
 * under a request's rules: its failure shows "Failed to load widget" until a load succeeds,
 * one unanswered after 20 s fails, and an answer after the widget has gone, after a newer
 * load, or after giving up is dropped. For reads of several steps or POST bodies. `load`
 * is given the key and the tick it loads for. */
export function useWidgetLoad<T>(
  tick: number,
  key: string,
  load: (key: string, tick: number) => Promise<T>,
): T | undefined {
  const { failed, begin } = useContext(WidgetStatus);
  const [data, setData] = useState<T>();
  const latest = useRef(load);
  useEffect(() => {
    latest.current = load;
  });
  useEffect(() => {
    let current = true;
    const end = begin();
    // `ajaxCall()` gives up after its timeout and retries (5 s, three more): a request
    // unanswered by then fails, its late answer dropped, so the next tick can ask again.
    const timer = setTimeout(() => {
      if (!current) return;
      current = false;
      failed(true);
      end();
    }, REQUEST_TIMEOUT);
    latest.current(key, tick).then(
      (found) => {
        clearTimeout(timer);
        if (current) {
          setData(found);
          failed(false);
        }
        end();
      },
      () => {
        clearTimeout(timer);
        if (current) failed(true);
        end();
      },
    );
    return () => {
      current = false;
      clearTimeout(timer);
      end();
    };
  }, [key, tick, failed, begin]);
  return data;
}

/** The widget's drawing, its failure shown as `fallback` until `resetKey` changes (the
 * next tick: stock clears the error when a tick succeeds). */
class Guard extends Component<
  { children: ReactNode; fallback: ReactNode; resetKey: number },
  { broken: boolean; key: number }
> {
  state = { broken: false, key: this.props.resetKey };

  static getDerivedStateFromError() {
    return { broken: true };
  }

  static getDerivedStateFromProps(
    props: { resetKey: number },
    state: { broken: boolean; key: number },
  ) {
    return props.resetKey === state.key
      ? null
      : { broken: false, key: props.resetKey };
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
  tickTimeout,
  children,
}: {
  title: string;
  link: string;
  editing: boolean;
  titleVisible?: boolean;
  controls: FrameControls;
  /** Seconds between ticks (`useTick()`); none, and the tick stays 0. */
  tickTimeout?: number;
  /** The widget, or nothing for a module ferrowall doesn't draw. */
  children?: ReactNode;
}) {
  const t = useTranslations();
  const [failed, setFailed] = useState(false);
  // The tick, and how many times its requests have all settled: each change of either arms
  // the next tick anew.
  const [round, setRound] = useState({ tick: 0, settled: 0 });
  const tick = round.tick;
  const pending = useRef(0);
  const begin = useCallback(() => {
    pending.current += 1;
    let ended = false;
    return () => {
      if (ended) return;
      ended = true;
      pending.current -= 1;
      if (pending.current === 0)
        setRound((now) => ({ ...now, settled: now.settled + 1 }));
    };
  }, []);
  const status = useMemo(() => ({ failed: setFailed, begin }), [begin]);
  // After the widget's own effects (children's run first), so this tick's requests have
  // begun: the next tick is armed once none is pending.
  useEffect(() => {
    if (tickTimeout === undefined || pending.current > 0) return undefined;
    // Only this timer moves the tick, and a new round clears it first: the next tick is
    // this round's plus one.
    const next = round.tick + 1;
    const timer = setTimeout(
      () => setRound((now) => ({ ...now, tick: next })),
      tickTimeout * 1000,
    );
    return () => clearTimeout(timer);
  }, [round, tickTimeout]);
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
        <WidgetTick.Provider value={tick}>
          <Guard fallback={<Failed />} resetKey={tick}>
            <WidgetStatus.Provider value={status}>
              {failed && <Failed />}
              <Box hidden={failed}>{children}</Box>
            </WidgetStatus.Provider>
          </Guard>
        </WidgetTick.Provider>
      )}
    </Paper>
  );
}
