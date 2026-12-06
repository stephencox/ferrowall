// Where the dashboard's widgets go: a saved entry read as stock's MainDashboardRepository
// reads it (`type` defaulting to the legacy `id`, sizes as numbers), and the places
// gridstack gives them with stock's options (`float: false`, `sizeToContent`, one-pixel
// rows): each widget, in its saved order (by `y`, then `x`), moved up as far as the widgets
// above it allow. Narrower grids scale places and widths as gridstack's `moveScale` does, one
// column lists them; the breakpoints are dashboard.volt's.

/** A saved widget as the page keeps it. */
export interface SavedWidget {
  id: string;
  type: string;
  x?: number;
  y?: number;
  w?: number;
  h?: number;
  /** The widget's own options (`widget` in the saved layout). */
  widget: Record<string, unknown>;
  /** The entry's other keys, saved back as they came. */
  extra: Record<string, unknown>;
}

/** A widget to place: its height measured, its minimum width its type's. */
export interface Sized extends SavedWidget {
  h: number;
  minW: number;
  /** Its place is this grid's own (a per-column layout), not the twelve-column one. */
  native?: boolean;
}

/** A widget placed: column, pixel row, width in columns, height in pixels. */
export interface Placed extends Sized {
  x: number;
  y: number;
  w: number;
}

const KNOWN = new Set(["id", "type", "x", "y", "w", "h", "widget"]);

function number(value: unknown): number | undefined {
  if (typeof value === "number" && Number.isFinite(value)) return value;
  if (typeof value === "string" && value.trim() !== "") {
    const parsed = Number(value);
    if (Number.isFinite(parsed)) return parsed;
  }
  return undefined;
}

/** A saved id or type as text; anything else is none. */
function name(value: unknown): string | undefined {
  return typeof value === "string" || typeof value === "number"
    ? String(value)
    : undefined;
}

/** A saved entry as `_normalize()` reads it: older ones use the id as the type. */
export function normalize(entry: Record<string, unknown>): SavedWidget {
  const id = name(entry.id) ?? name(entry.type) ?? "";
  const extra: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(entry))
    if (!KNOWN.has(key)) extra[key] = value;
  const widget =
    entry.widget &&
    typeof entry.widget === "object" &&
    !Array.isArray(entry.widget)
      ? (entry.widget as Record<string, unknown>)
      : {};
  const found: SavedWidget = {
    id,
    type: name(entry.type) ?? name(entry.id) ?? "",
    widget,
    extra,
  };
  for (const key of ["x", "y", "w", "h"] as const) {
    const value = number(entry[key]);
    if (value !== undefined) found[key] = value;
  }
  return found;
}

/** The grid's columns at `width` pixels (`breakpoints`: 500 → 1, 900 → 3, else 12). */
export function columnsFor(width: number): number {
  if (width <= 500) return 1;
  if (width <= 900) return 3;
  return 12;
}

/** The widgets' places in a grid of `columns`, in placing order. */
export function layoutFor(widgets: Sized[], columns: number): Placed[] {
  // Saved order: by row, then column; a widget without a place goes last.
  const ordered = widgets
    .map((widget, index) => ({ widget, index }))
    .sort((a, b) => {
      const ay = a.widget.y ?? Infinity;
      const by = b.widget.y ?? Infinity;
      if (ay !== by) return ay - by;
      const ax = a.widget.x ?? 0;
      const bx = b.widget.x ?? 0;
      return ax !== bx ? ax - bx : a.index - b.index;
    })
    .map(({ widget }) => widget);
  const placed: Placed[] = [];
  for (const widget of ordered) {
    const savedW = widget.w ?? 1;
    const savedX = widget.x ?? 0;
    const own = columns === 12 || widget.native === true;
    let w = own
      ? savedW
      : columns === 1
        ? 1
        : Math.round((savedW * columns) / 12);
    let x = own
      ? savedX
      : columns === 1
        ? 0
        : Math.round((savedX * columns) / 12);
    w = Math.min(Math.max(w, widget.minW, 1), columns);
    x = Math.min(Math.max(x, 0), columns - w);
    // As far up as the widgets already placed over these columns allow.
    const y = placed
      .filter((other) => other.x < x + w && x < other.x + other.w)
      .reduce((lowest, other) => Math.max(lowest, other.y + other.h), 0);
    placed.push({ ...widget, x, y, w });
  }
  return placed;
}
