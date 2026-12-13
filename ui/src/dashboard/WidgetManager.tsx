// opnsense_widgets.js's WidgetManager and WidgetInstance with dashboard.volt's repository:
// the user's widgets from /api/core/dashboard/get_dashboard, each in its frame and its saved
// place (layout.ts packs them as gridstack does), ticking on its own `tickTimeout` while the
// dashboard is shown. "Edit Dashboard" shows each widget's controls and the Add Widget and
// Restore default layout buttons; a change shows Save, which posts `{options, widgets,
// layouts}` as stock does and leaves edit mode (a refusal, such as the size limit, is shown
// and the layout kept). Restore loads the default layout to be saved, as stock's does. A
// module ferrowall doesn't draw yet shows "Failed to load widget" and is kept on save.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import ButtonGroup from "@mui/material/ButtonGroup";
import Checkbox from "@mui/material/Checkbox";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControlLabel from "@mui/material/FormControlLabel";
import FormGroup from "@mui/material/FormGroup";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import AddCircleIcon from "@mui/icons-material/AddCircle";
import EditIcon from "@mui/icons-material/Edit";
import RestoreIcon from "@mui/icons-material/SettingsBackupRestore";
import { useCallback, useEffect, useRef, useState } from "react";
import { call } from "../api";
import { Choice } from "../forms/Choice";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { usePhone } from "../phone";
import {
  columnsFor,
  layoutFor,
  normalize,
  type Placed,
  type SavedWidget,
} from "./layout";
import {
  useTick,
  WidgetFrame,
  withDefaults,
  type WidgetOption,
  type WidgetType,
} from "./Widget";
import { widgets as installed } from "./widgets";

const API = "/api/core/dashboard/";

/** An option's value as a field shows it. */
function shown(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? String(value)
    : "";
}
/** Room between widgets (gridstack's `margin: 5` each side). */
const GAP = 10;
/** A widget's height before it is measured. */
const UNMEASURED = 100;
/** The grid's width before it is measured (twelve columns' worth). */
const WIDEST = 1200;

export interface Module {
  id: string;
  module: string;
  link: string;
  multiple: boolean;
  translations: Record<string, string>;
}

interface Answer {
  modules: Module[];
  dashboard: {
    options?: unknown;
    widgets?: Array<Record<string, unknown>>;
    layouts?: Layouts;
  };
}

type Layouts = Record<
  string,
  Record<string, { id: string; x: number; y: number; w: number; h: number }>
>;

/** `_normalize()`: the modules, options, widgets and per-column layouts. */
function read(answer: Answer) {
  return {
    modules: answer.modules,
    options: answer.dashboard.options ?? {},
    instances: (answer.dashboard.widgets ?? []).map(normalize),
    layouts: answer.dashboard.layouts ?? {},
  };
}

/** One widget, given its frame's tick and its options with their defaults (a type whose
 * options come from an endpoint applies them itself). */
function Ticking({
  type,
  config,
  translations,
  w,
  width,
  columns,
  onConfig,
  onTitle,
}: {
  type: WidgetType;
  config: Record<string, unknown>;
  translations: Record<string, string>;
  w: number;
  width: number;
  columns: number;
  onConfig: (config: Record<string, unknown>) => void;
  onTitle: (title: string | undefined) => void;
}) {
  const tick = useTick();
  const Widget = type.component;
  const options =
    type.optionsFrom === undefined ? type.options?.(translations) : undefined;
  return (
    <Widget
      config={options ? withDefaults(config, options) : config}
      translations={translations}
      tick={tick}
      w={w}
      width={width}
      columns={columns}
      onConfig={onConfig}
      onTitle={onTitle}
    />
  );
}

/** The options dialog of a type whose options are built from `optionsFrom`'s answer,
 * asked when the dialog opens. */
function AskingOptionsDialog({
  type,
  translations,
  ...props
}: {
  type: WidgetType;
  translations: Record<string, string>;
  title: string;
  config: Record<string, unknown>;
  onSave: (config: Record<string, unknown>) => void;
  onClose: () => void;
}) {
  const [answer, setAnswer] = useState<{ found: unknown }>();
  const from = type.optionsFrom;
  const paths = from === undefined ? [] : Array.isArray(from) ? from : [from];
  const asked = paths.join("\n");
  useEffect(() => {
    if (asked === "") return undefined;
    let alive = true;
    const list = asked.split("\n");
    Promise.all(list.map((path) => call<unknown>("GET", path))).then(
      (found) => {
        if (alive) setAnswer({ found: list.length === 1 ? found[0] : found });
      },
      () => {
        if (alive) setAnswer({ found: undefined });
      },
    );
    return () => {
      alive = false;
    };
  }, [asked]);
  if (asked !== "" && answer === undefined) return null;
  return (
    <OptionsDialog
      {...props}
      options={type.options?.(translations, answer?.found) ?? {}}
    />
  );
}

/** A select's choices: its parent's value's when it depends on another (`dependsOn`). */
function choicesOf(
  option: WidgetOption,
  current: Record<string, unknown>,
): Array<{ value: string; label: string }> {
  return option.dependsOn !== undefined && option.optionsByValue !== undefined
    ? (option.optionsByValue[shown(current[option.dependsOn])] ?? [])
    : (option.options ?? []);
}

/** The options dialog (`showOptionsDialog()`): each option's field, OK saves them. */
function OptionsDialog({
  title,
  options,
  config,
  onSave,
  onClose,
}: {
  title: string;
  options: Record<string, WidgetOption>;
  config: Record<string, unknown>;
  onSave: (config: Record<string, unknown>) => void;
  onClose: () => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  // As the dialog's updateOptions() runs once when drawn: a select whose saved value is no
  // longer among its choices shows (and saves) its first, parents before their dependents.
  const [values, setValues] = useState(() => {
    const start = withDefaults(config, options);
    const ordered = Object.entries(options).sort(
      ([, a], [, b]) =>
        Number(a.dependsOn !== undefined) - Number(b.dependsOn !== undefined),
    );
    for (const [key, option] of ordered) {
      if (option.type !== "select") continue;
      const choices = choicesOf(option, start).map((choice) => choice.value);
      if (choices.length > 0 && !choices.includes(shown(start[key])))
        start[key] = choices[0];
    }
    return start;
  });
  const set = (key: string, value: unknown) =>
    setValues((current) => {
      const next = { ...current, [key]: value };
      // The dialog's updateOptions(): a dependent keeps its value while it is still a
      // choice, else takes the first.
      for (const [name, option] of Object.entries(options)) {
        if (option.dependsOn !== key) continue;
        const choices = choicesOf(option, next).map((choice) => choice.value);
        if (!choices.includes(shown(next[name]))) next[name] = choices[0];
      }
      return next;
    });
  return (
    <Dialog fullScreen={phone} open onClose={onClose} fullWidth maxWidth="sm">
      <DialogTitle>{title}</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          {Object.entries(options).map(([key, option]) => {
            const value = values[key];
            const label = option.title ?? key;
            switch (option.type) {
              case "checkbox":
                return (
                  <FormControlLabel
                    key={key}
                    label={label}
                    control={
                      <Checkbox
                        checked={value === true}
                        onChange={(event) => set(key, event.target.checked)}
                      />
                    }
                  />
                );
              case "select":
                return (
                  <Choice
                    key={key}
                    label={label}
                    value={shown(value)}
                    options={choicesOf(option, values).map((choice) => [
                      choice.value,
                      choice.label,
                    ])}
                    onChange={(chosen) => set(key, chosen)}
                  />
                );
              case "select_multiple": {
                const chosen = Array.isArray(value) ? value.map(String) : [];
                return (
                  <FormGroup key={key} aria-label={label}>
                    {(option.options ?? []).map((choice) => (
                      <FormControlLabel
                        key={choice.value}
                        label={choice.label}
                        control={
                          <Checkbox
                            checked={chosen.includes(choice.value)}
                            onChange={(event) =>
                              set(
                                key,
                                event.target.checked
                                  ? [...chosen, choice.value]
                                  : chosen.filter(
                                      (item) => item !== choice.value,
                                    ),
                              )
                            }
                          />
                        }
                      />
                    ))}
                  </FormGroup>
                );
              }
              case "text":
              case "textarea":
                return (
                  <TextField
                    key={key}
                    label={label}
                    placeholder={option.placeholder}
                    multiline={option.type === "textarea"}
                    minRows={option.type === "textarea" ? 6 : undefined}
                    slotProps={{
                      htmlInput: { maxLength: option.maxlength ?? 8192 },
                    }}
                    value={shown(value)}
                    onChange={(event) => set(key, event.target.value)}
                  />
                );
              default:
                return null;
            }
          })}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button
          variant="contained"
          onClick={() => {
            // An empty multiple choice is the option's default, as stock submits it.
            const submitted: Record<string, unknown> = {};
            for (const [key, option] of Object.entries(options)) {
              const value = values[key];
              submitted[key] =
                option.type === "select_multiple" &&
                !(Array.isArray(value) && value.length > 0)
                  ? option.default
                  : (value ?? option.default);
            }
            onSave(submitted);
          }}
        >
          {t("OK")}
        </Button>
        <Button onClick={onClose}>{t("Cancel")}</Button>
      </DialogActions>
    </Dialog>
  );
}

/** Add Widget: the modules not shown (the multiple ones always), by title. */
function AddDialog({
  modules,
  instances,
  onAdd,
  onClose,
}: {
  modules: Module[];
  instances: SavedWidget[];
  onAdd: (types: string[]) => void;
  onClose: () => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  const [chosen, setChosen] = useState<string[]>([]);
  const count = (id: string) =>
    instances.filter((instance) => instance.type === id).length;
  const title = (module: Module) => module.translations.title ?? module.id;
  const offered = modules
    .filter((module) => module.multiple || count(module.id) === 0)
    .sort((a, b) => title(a).localeCompare(title(b)));
  return (
    <Dialog fullScreen={phone} open onClose={onClose}>
      <DialogTitle>{t("Add Widget")}</DialogTitle>
      <DialogContent>
        <FormGroup>
          {offered.map((module) => (
            <FormControlLabel
              key={module.id}
              label={
                module.multiple && count(module.id) > 0
                  ? `${title(module)} (${count(module.id)})`
                  : title(module)
              }
              control={
                <Checkbox
                  checked={chosen.includes(module.id)}
                  onChange={(event) =>
                    setChosen((current) =>
                      event.target.checked
                        ? [...current, module.id]
                        : current.filter((id) => id !== module.id),
                    )
                  }
                />
              }
            />
          ))}
        </FormGroup>
      </DialogContent>
      <DialogActions>
        <Button variant="contained" onClick={() => onAdd(chosen)}>
          {t("Add")}
        </Button>
        <Button onClick={onClose}>{t("Cancel")}</Button>
      </DialogActions>
    </Dialog>
  );
}

/** `_createInstanceId()`: the type itself first, then the type with a random suffix. */
function instanceId(type: string, instances: SavedWidget[]): string {
  if (!instances.some((instance) => instance.id === type)) return type;
  // Without a secure context (plain HTTP) there is no randomUUID: stock's time and random.
  const unique =
    typeof crypto.randomUUID === "function"
      ? crypto.randomUUID()
      : `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
  return `${type}-${unique}`;
}

export function WidgetManager({
  registry = installed,
}: {
  /** The widgets ferrowall draws, by module file. */
  registry?: Record<string, WidgetType>;
}) {
  const t = useTranslations();
  const [modules, setModules] = useState<Module[]>();
  const [options, setOptions] = useState<unknown>({});
  const [instances, setInstances] = useState<SavedWidget[]>([]);
  const [layouts, setLayouts] = useState<Layouts>({});
  const [editing, setEditing] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [failure, setFailure] = useState<string>();
  const [adding, setAdding] = useState(false);
  const [restoring, setRestoring] = useState(false);
  const [configuring, setConfiguring] = useState<string>();
  // Titles widgets gave their frames (`callbacks.updateTitle`), by instance.
  const [titles, setTitles] = useState<Record<string, string>>({});
  const retitle = useCallback((id: string, title: string | undefined) => {
    setTitles((current) => {
      if (current[id] === title) return current;
      const next = { ...current };
      if (title === undefined) delete next[id];
      else next[id] = title;
      return next;
    });
  }, []);
  const [heights, setHeights] = useState<Record<string, number>>({});
  const [width, setWidth] = useState<number>();
  const grid = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let alive = true;
    call<Answer>("GET", `${API}get_dashboard`).then(
      (answer) => {
        if (!alive) return;
        const found = read(answer);
        setModules(found.modules);
        setOptions(found.options);
        setInstances(found.instances);
        setLayouts(found.layouts);
      },
      (error: unknown) => {
        if (alive) setFailure(describe(error));
      },
    );
    return () => {
      alive = false;
    };
  }, []);

  // The grid's width picks its columns (stock's breakpoints); none measured is the widest.
  useEffect(() => {
    // The grid is drawn once the modules are read, and is measured again whenever they change.
    const element = grid.current;
    if (!modules || !element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver((entries) => {
      const found = entries[entries.length - 1]?.contentRect.width;
      if (found) setWidth(found);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [modules]);

  // Each widget's drawn height, kept as it changes; the observer goes with the widget.
  const measure = useCallback(
    (id: string) => (element: HTMLDivElement | null) => {
      if (!element || typeof ResizeObserver === "undefined") return undefined;
      const observer = new ResizeObserver(() => {
        const height = element.getBoundingClientRect().height;
        setHeights((current) =>
          current[id] === height ? current : { ...current, [id]: height },
        );
      });
      observer.observe(element);
      return () => observer.disconnect();
    },
    [],
  );

  if (!modules)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );

  const columns = width === undefined ? 12 : columnsFor(width);
  const moduleOf = (instance: SavedWidget) =>
    modules.find((module) => module.id === instance.type);
  const typeOf = (instance: SavedWidget) => {
    const module = moduleOf(instance);
    return module ? registry[module.module] : undefined;
  };
  /** A height within the widget's type's cap. */
  /** A capped type's cap: its saved height, as createGridItem() makes a numeric
   * sizeToContent of it, when the layout has one above 0; else the type's own. */
  const capOf = (instance: SavedWidget) => {
    const most = typeOf(instance)?.maxHeight;
    if (most === undefined) return undefined;
    const loaded = instances.find((own) => own.id === instance.id)?.h;
    return loaded !== undefined && loaded > 0 ? loaded : most;
  };
  const capped = (instance: SavedWidget, height: number) => {
    const cap = capOf(instance);
    return cap === undefined ? height : Math.min(height, cap);
  };
  /** The widgets sized, at `count` columns their places for it when saved. */
  const sizedFor = (count: number) =>
    instances.map((instance) => {
      const saved = layouts[String(count)]?.[instance.id];
      return {
        ...instance,
        ...(saved ? { x: saved.x, y: saved.y, w: saved.w, native: true } : {}),
        h:
          capped(instance, heights[instance.id] ?? instance.h ?? UNMEASURED) +
          GAP,
        minW: typeOf(instance)?.minW ?? 2,
      };
    });
  const sized = sizedFor(columns);
  const placed = layoutFor(sized, columns);
  const bottom = placed.reduce(
    (lowest, item) => Math.max(lowest, item.y + item.h),
    0,
  );

  /** The height a widget is saved with: as drawn, but a module ferrowall doesn't draw
   * keeps the one it came with (stock caps a widget such as Interfaces at it). */
  const savedHeight = (item: Placed) => {
    const loaded = instances.find((own) => own.id === item.id)?.h;
    if (!typeOf(item) && loaded !== undefined) return loaded;
    // A capped widget keeps its cap: its drawn height saved would be its cap from then on,
    // and ferrowall has no control to raise it (stock's vertical resize).
    return capOf(item) ?? item.h - GAP;
  };

  /** A change of the user's: the places as now drawn, with `edit` made to one, kept as
   * this grid's layout (every widget's, so none keeps a place from before its height
   * changed); on the twelve-column grid the widgets' own places too, as gridstack keeps
   * the full layout apart from a narrower one's. */
  const change = (id: string, edit: (item: Placed) => Partial<Placed>) => {
    const moved = placed.map((item) =>
      item.id === id ? { ...item, ...edit(item) } : item,
    );
    if (columns === 12)
      setInstances(
        instances.map((instance) => {
          const item = moved.find((found) => found.id === instance.id);
          return item
            ? { ...instance, x: item.x, y: item.y, w: item.w }
            : instance;
        }),
      );
    setLayouts((current) => ({
      ...current,
      [String(columns)]: Object.fromEntries(
        moved.map((item) => [
          item.id,
          {
            id: item.id,
            x: item.x,
            y: item.y,
            w: item.w,
            h: savedHeight(item),
          },
        ]),
      ),
    }));
    setDirty(true);
  };
  const overlapping = (item: Placed, other: Placed) =>
    other.id !== item.id &&
    other.x < item.x + item.w &&
    item.x < other.x + other.w;
  const move = (item: Placed, direction: "left" | "right" | "up" | "down") => {
    const at = placed.indexOf(item);
    switch (direction) {
      case "left":
        return change(item.id, () => ({ x: Math.max(item.x - 1, 0) }));
      case "right":
        return change(item.id, () => ({
          x: Math.min(item.x + 1, columns - item.w),
        }));
      case "up": {
        const above = placed
          .slice(0, at)
          .filter((other) => overlapping(item, other))
          .pop();
        if (above) change(item.id, () => ({ y: above.y - 1 }));
        return;
      }
      case "down": {
        const below = placed
          .slice(at + 1)
          .find((other) => overlapping(item, other));
        if (below) change(item.id, () => ({ y: below.y + 1 }));
        return;
      }
    }
  };
  const resize = (item: Placed, by: -1 | 1) =>
    change(item.id, () => {
      const w = Math.min(Math.max(item.w + by, item.minW), columns);
      return { w, x: Math.min(item.x, columns - w) };
    });
  const remove = (id: string) => {
    setInstances(instances.filter((instance) => instance.id !== id));
    setDirty(true);
  };
  const add = (types: string[]) => {
    setAdding(false);
    if (types.length === 0) return;
    const added = [...instances];
    for (const type of types) {
      const module = modules?.find((one) => one.id === type);
      const w = module ? registry[module.module]?.w : undefined;
      added.push({
        id: instanceId(type, added),
        type,
        widget: {},
        extra: {},
        ...(w === undefined ? {} : { w }),
      });
    }
    setInstances(added);
    setDirty(true);
  };
  const duplicate = (item: Placed) => {
    setInstances([
      ...instances,
      {
        id: instanceId(item.type, instances),
        type: item.type,
        widget: structuredClone(item.widget),
        w: item.w,
        extra: {},
      },
    ]);
    setDirty(true);
  };
  const configure = (id: string, widget: Record<string, unknown>) => {
    setInstances(
      instances.map((instance) =>
        instance.id === id ? { ...instance, widget } : instance,
      ),
    );
    setDirty(true);
  };
  const save = async () => {
    setSaving(true);
    setFailure(undefined);
    const own: Layouts[string] = {};
    // The widgets keep the twelve-column places, as gridstack's save() gives them on any
    // grid; this grid's own go to its layout.
    const full = columns === 12 ? placed : layoutFor(sizedFor(12), 12);
    for (const item of placed)
      own[item.id] = {
        id: item.id,
        x: item.x,
        y: item.y,
        w: item.w,
        h: savedHeight(item),
      };
    const widgets = instances.map((instance) => {
      const item = full.find((found) => found.id === instance.id);
      const place = {
        x: item?.x ?? 0,
        y: item?.y ?? 0,
        w: item?.w ?? 1,
        h: item ? savedHeight(item) : (instance.h ?? UNMEASURED),
      };
      return {
        ...instance.extra,
        ...place,
        id: instance.id,
        type: instance.type,
        widget: instance.widget,
      };
    });
    // `_pruneLayouts()`: each column count's places of the widgets still there.
    const kept: Layouts = {};
    for (const [count, layout] of Object.entries(layouts)) {
      kept[count] = Object.fromEntries(
        Object.entries(layout).filter(([id]) => id in own),
      );
    }
    kept[String(columns)] = own;
    try {
      const answer = await call<{ result?: string }>(
        "POST",
        `${API}save_widgets`,
        {
          options,
          widgets,
          layouts: kept,
        },
      );
      if (answer.result !== "saved")
        throw new Error(t("Failed to save dashboard"));
      setLayouts(kept);
      setDirty(false);
      setEditing(false);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setSaving(false);
    }
  };
  const restore = async () => {
    setRestoring(false);
    try {
      const found = read(await call<Answer>("GET", `${API}get_defaults`));
      setModules(found.modules);
      setOptions(found.options);
      setInstances(found.instances);
      setLayouts(found.layouts);
      setEditing(true);
      setDirty(true);
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };

  const configured = instances.find((instance) => instance.id === configuring);
  const configuredType = configured ? typeOf(configured) : undefined;
  const configuredModule = configured ? moduleOf(configured) : undefined;

  return (
    <Box>
      <Stack
        direction="row"
        spacing={1}
        sx={{ justifyContent: "flex-end", mb: 1 }}
      >
        {dirty && (
          <Button
            variant="contained"
            disabled={saving}
            onClick={() => void save()}
          >
            {t("Save")}
          </Button>
        )}
        <ButtonGroup variant="outlined">
          {editing && (
            <Button
              aria-label={t("Add Widget")}
              title={t("Add Widget")}
              onClick={() => setAdding(true)}
            >
              <AddCircleIcon fontSize="small" />
            </Button>
          )}
          {editing && (
            <Button
              aria-label={t("Restore default layout")}
              title={t("Restore default layout")}
              onClick={() => setRestoring(true)}
            >
              <RestoreIcon fontSize="small" />
            </Button>
          )}
          <Button
            aria-label={t("Edit Dashboard")}
            title={t("Edit Dashboard")}
            aria-pressed={editing}
            onClick={() => setEditing(!editing)}
          >
            <EditIcon fontSize="small" />
          </Button>
        </ButtonGroup>
      </Stack>
      {failure && (
        <Alert severity="error" sx={{ mb: 1 }}>
          {failure}
        </Alert>
      )}
      <Box ref={grid} sx={{ position: "relative", height: bottom }}>
        {placed.map((item) => {
          const module = moduleOf(item);
          const type = typeOf(item);
          const translations = module?.translations ?? {};
          const title = translations.title ?? item.type;
          return (
            <Box
              key={item.id}
              data-x={item.x}
              data-y={item.y}
              data-w={item.w}
              sx={{
                position: "absolute",
                left: `calc(${(item.x / columns) * 100}% + ${GAP / 2}px)`,
                width: `calc(${(item.w / columns) * 100}% - ${GAP}px)`,
                top: item.y + GAP / 2,
                maxHeight: capOf(item),
                overflow: capOf(item) === undefined ? undefined : "auto",
              }}
              ref={measure(item.id)}
            >
              <WidgetFrame
                title={titles[item.id] ?? title}
                link={module?.link ?? ""}
                editing={editing}
                titleVisible={type?.titleVisible}
                tickTimeout={type ? (type.tickTimeout ?? 10) : undefined}
                controls={{
                  onRemove: () => remove(item.id),
                  onOptions: type?.options
                    ? () => setConfiguring(item.id)
                    : undefined,
                  onDuplicate: module?.multiple
                    ? () => duplicate(item)
                    : undefined,
                  onMove: (direction) => move(item, direction),
                  onWidth: (by) => resize(item, by),
                }}
              >
                {type && (
                  <Ticking
                    type={type}
                    config={item.widget}
                    translations={translations}
                    w={item.w}
                    width={((width ?? WIDEST) * item.w) / columns}
                    columns={columns}
                    onConfig={(widget) => configure(item.id, widget)}
                    onTitle={(given) => retitle(item.id, given)}
                  />
                )}
              </WidgetFrame>
            </Box>
          );
        })}
      </Box>
      {adding && (
        <AddDialog
          modules={modules}
          instances={instances}
          onAdd={add}
          onClose={() => setAdding(false)}
        />
      )}
      {restoring && (
        <Dialog open onClose={() => setRestoring(false)}>
          <DialogTitle>{t("Restore default layout")}</DialogTitle>
          <DialogContent>
            {t("Are you sure you want to restore the default widget layout?")}
          </DialogContent>
          <DialogActions>
            <Button variant="contained" onClick={() => void restore()}>
              {t("OK")}
            </Button>
            <Button onClick={() => setRestoring(false)}>{t("Cancel")}</Button>
          </DialogActions>
        </Dialog>
      )}
      {configured && configuredType?.options && (
        <AskingOptionsDialog
          type={configuredType}
          translations={configuredModule?.translations ?? {}}
          title={
            configuredType.dialogTitle?.(
              configuredModule?.translations ?? {},
            ) ?? t("Options")
          }
          config={configured.widget}
          onSave={(widget) => {
            configure(configured.id, widget);
            setConfiguring(undefined);
          }}
          onClose={() => setConfiguring(undefined)}
        />
      )}
    </Box>
  );
}
