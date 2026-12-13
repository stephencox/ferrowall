// A grid over a model's items, as opnsense_bootgrid.js's UIBootgrid draws the stock ones:
// the columns of the form's grid (getFormGrid()), server-side paging, sorting and search,
// a toggle for `rowtoggle` columns, and add, edit, clone and delete through the edit dialog.
import AddIcon from "@mui/icons-material/Add";
import ArrowDownwardIcon from "@mui/icons-material/ArrowDownward";
import ArrowUpwardIcon from "@mui/icons-material/ArrowUpward";
import ContentCopyIcon from "@mui/icons-material/ContentCopy";
import DeleteIcon from "@mui/icons-material/Delete";
import EditIcon from "@mui/icons-material/Edit";
import CheckIcon from "@mui/icons-material/Check";
import CloseIcon from "@mui/icons-material/Close";
import CloseFullscreenIcon from "@mui/icons-material/CloseFullscreen";
import AddBoxOutlinedIcon from "@mui/icons-material/AddBoxOutlined";
import IndeterminateCheckBoxOutlinedIcon from "@mui/icons-material/IndeterminateCheckBoxOutlined";
import OpenInFullIcon from "@mui/icons-material/OpenInFull";
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import SquareIcon from "@mui/icons-material/Square";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Chip from "@mui/material/Chip";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import FormControlLabel from "@mui/material/FormControlLabel";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableContainer from "@mui/material/TableContainer";
import TableHead from "@mui/material/TableHead";
import TablePagination, {
  tablePaginationClasses,
} from "@mui/material/TablePagination";
import TableRow from "@mui/material/TableRow";
import TableSortLabel from "@mui/material/TableSortLabel";
import Tooltip from "@mui/material/Tooltip";
import TextField from "@mui/material/TextField";
import { alpha, useTheme, type CSSProperties } from "@mui/material/styles";
import useMediaQuery from "@mui/material/useMediaQuery";
import {
  Fragment,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { call } from "../api";
import { describe, refused } from "../forms/describe";
import { peek } from "../lastData";
import type { FieldRenderer, Opened, Shown } from "../forms/FormBody";
import type {
  FieldValue,
  FormDefinition,
  FormGrid,
  GridColumn,
} from "../forms/types";
import { decodeEntities } from "../html";
import { useTranslations } from "../i18n";
import { useRequest } from "../request";
import { Empty, Failure, Loading } from "../shell/states";
import type { Saved } from "../forms/ModelForm";
import { cardLayout } from "./cards";
import { EditDialog } from "./EditDialog";
import { GridCards, type CardItem } from "./GridCards";
import {
  searchRequest,
  shownValue,
  type Row,
  type SearchRequest,
  type SearchResult,
} from "./search";
import { dateTime, isoDateTime } from "./datetime";

/** The stock grid's page sizes; "All" is -1. */
const ROW_COUNTS = [50, 100, 200, 500, 1000];
/** The stock grid waits this long after the last key before searching. */
const SEARCH_DELAY = 1000;

export interface Endpoints {
  search: string;
  /** Each of these is followed by an item's uuid, as the stock grid's `crud` URLs are. */
  get: string;
  add?: string;
  set?: string;
  del?: string;
  toggle?: string;
}

interface Props {
  grid: FormGrid;
  /** The edit dialog's form; a grid without one only searches, as the stock grids given
   * only a `search` URL do: no commands. */
  dialog?: FormDefinition;
  endpoints: Endpoints;
  /** The edit dialog's title. */
  title?: string;
  apply?: string;
  /** An item to open for editing straight away, as a page's `openDialog(uuid)` does. */
  open?: string;
  /** The page's rule for which of the dialog's fields show. */
  shown?: Shown;
  /** The page's rule for which dialog sections are open. */
  opened?: Opened;
  /** The page's own markup for some of the dialog's fields, by field id. */
  renderers?: Record<string, FieldRenderer>;
  /** The page's own column formatters (UIBootgrid's `options.formatters`), by name. */
  formatters?: Record<string, (row: Row, column: GridColumn) => ReactNode>;
  /** The column whose cells carry the row's edit button (a page's own formatter drawing
   * `command-edit` there, as IDS's rules grid does): no commands column then. */
  editColumn?: string;
  /** The row field that names a row in the endpoints' URLs (UIBootgrid's `datakey`), when
   * it isn't the grid's identifier column. */
  datakey?: string;
  /** A page's own commands for a row (UIBootgrid's `commands`), before the usual ones;
   * `add` opens a new item of another kind (a command override's `command_add`). */
  rowCommands?: (row: Row, add: (override: Override) => void) => ReactNode;
  /** A row's child rows (Tabulator's `dataTree`, from `_children`): a row with any gets an
   * expand control in the `tree` column, and they are drawn under it while it is open.
   * Rows start closed; a row whose children grew in a save is opened (`expandDataTree()`). */
  childRows?: (row: Row) => Row[];
  /** The other kind of item a row stands for (UIBootgrid's command overrides, a host's
   * alias): its endpoints and dialog, used by that row's edit, copy, delete and toggle. */
  override?: (row: Row) => Override | undefined;
  /** The commands a row offers, when the page's `commands` formatter narrows them. */
  commands?: (row: Row) => Command[];
  /** The page's own `rowtoggle`, drawn as the stock play button ("Enable" or "Disable"):
   * whether a row is on, and the value a click posts after its uuid (`data-value`). */
  toggled?: (row: Row) => { on: boolean; value: string };
  /** The page's own buttons beside Add and Delete (`grid_commands`). */
  actions?: ReactNode;
  /** Changed by the page to search again, as its `bootgrid('reload')` does. */
  reload?: number;
  /** Whether rows can be selected; a page's `templates: {select: ''}` turns it off. */
  select?: boolean;
  /** The page's `requestHandler`: what it adds to each search request. A new function is a
   * new search, so keep one between renders (`useCallback`, or a module-level function). */
  requestHandler?: (request: SearchRequest) => Record<string, unknown>;
  /** What the search's answer is kept under, when not the body `requestHandler` makes: one
   * that names the same rows each time, for a body that carries the time it is sent. The
   * body sent is unchanged. A new function is a new search, as with `requestHandler`. */
  searchKey?: (request: SearchRequest) => unknown;
  /** The page's own `rowCount` choices; -1 is "All". */
  rowCounts?: number[];
  /** Told the search phrase each time it is searched for. */
  onPhrase?: (phrase: string) => void;
  /** The phrase searched for at first (`initialSearchPhrase`). */
  initialPhrase?: string;
  /** Given each search's whole answer, as a page's `responseHandler` reads it, and whether
   * it is the kept answer shown until the fresh one is in (`kept`): what a page takes from
   * that one may be hours old, so nothing that acts may be drawn from it. */
  onResult?: (
    answer: SearchResult & Record<string, unknown>,
    from: { kept: boolean },
  ) => void;
  /** Answers the searches here instead of `endpoints.search`, as a grid with `ajax: false`
   * pages, sorts and searches the rows it was given. A new function is a new search too. */
  source?: (request: SearchRequest) => Promise<SearchResult>;
  /** A row to turn to (`setPageByRowId`), by its 1-based number; a new object each time. */
  jump?: { row: number };
  /** Told each save's answer from the edit dialog (a page's `ajaxComplete` handler). */
  onSaved?: (answer: Saved) => void;
  /** Told the selected rows' keys each time they change (`getSelectedRows`). */
  onSelect?: (keys: string[]) => void;
  /** The rows to draw, from those an answer gave (a page's `responseHandler` that builds a
   * tree): bucket rows among them are drawn by `groupRow`. */
  rows?: (rows: Row[]) => Row[];
  /** A row drawn across the whole table instead of by its columns, or nothing for an
   * ordinary row. */
  groupRow?: (row: Row) => ReactNode | undefined;
  /** Whether a row can be selected (`selectableRowsCheck`); every row without it. */
  selectable?: (row: Row) => boolean;
  /** A row's own toggle state, for a page whose `rowtoggle` reads its own field (on when
   * Destination NAT's `disabled` is 0); `null` draws no toggle. */
  toggleOn?: (row: Row) => boolean | null;
  /** The values a new item's dialog starts with, over the server's defaults. */
  addDefaults?: Record<string, FieldValue>;
  /** A new item's dialog opened straight away (a page's `.command-add` click on load). */
  startAdding?: boolean;
  /** What the page's `requestHandler` adds to each get, as a query (`connection=<uuid>`). */
  getQuery?: string;
  /** Told after the page's Apply ran (the stock button's `data_service_widget` refresh). */
  onApplied?: () => void;
  /** The columns a phone's card shows as its title and status, over `cardLayout()`'s rules. */
  card?: { title?: string; status?: string };
}

export type Command = "edit" | "copy" | "delete";

const COMMAND_ICONS: Record<Command, ReactNode> = {
  edit: <EditIcon fontSize="small" />,
  copy: <ContentCopyIcon fontSize="small" />,
  delete: <DeleteIcon fontSize="small" />,
};

/** Another kind of item a grid's row or command works on: its endpoints, edit dialog and
 * title, and the query its get carries (the page's `requestHandler` for it). */
export interface Override {
  endpoints: Endpoints;
  dialog: FormDefinition;
  title: string;
  getQuery?: string;
}

/** `url` with `query` added to its query string, when there is one. */
function withQuery(url: string, query?: string) {
  if (!query) return url;
  return `${url}${url.includes("?") ? "&" : "?"}${query}`;
}

/** `byteFormat(value, decimals, is_number)` (opnsense_ui.js): bytes by 1024, or with
 * `isNumber` a count by 1000 (K, M, B for billions...), decimals once past the base. */
export function byteFormat(
  value: number,
  decimals: number,
  isNumber = false,
): string {
  const base = isNumber ? 1000 : 1024;
  const units = isNumber
    ? ["", "K", "M", "B", "T", "P", "E", "Z", "Y"]
    : ["Bytes", "KB", "MB", "GB", "TB", "PB", "EB", "ZB", "YB"];
  const index = value === 0 ? 0 : Math.floor(Math.log(value) / Math.log(base));
  return `${(value / base ** index).toFixed(index === 0 ? 0 : decimals)} ${units[index] ?? ""}`;
}

/** What a search asks: the stock request, the body posted for it, which the page's
 * `requestHandler` makes from it, and the key its answer is kept under (the body, or the
 * page's `searchKey`). The kept answer is looked up by the same key, so the two can't drift
 * apart. */
function searchCall(
  current: number,
  rowCount: number,
  sort: { column: string; dir: "asc" | "desc" } | undefined,
  phrase: string,
  requestHandler?: (request: SearchRequest) => Record<string, unknown>,
  searchKey?: (request: SearchRequest) => unknown,
): { request: SearchRequest; body: unknown; key: unknown } {
  const order = sort ? { [sort.column]: sort.dir } : {};
  const request = searchRequest(current, rowCount, order, phrase);
  const body = requestHandler ? requestHandler(request) : request;
  return { request, body, key: searchKey ? searchKey(request) : body };
}

type Editing = (
  | { kind: "add" }
  | { kind: "edit"; uuid: string }
  | { kind: "copy"; uuid: string }
) & { override?: Override };

/** Plain text in a cell keeps to one line, cut off with an ellipsis as in stock's grid, and
 * shows in full on hover; anything a formatter draws keeps its own layout. */
function clipped(content: ReactNode): ReactNode {
  if (typeof content !== "string" || content === "") return content;
  return (
    <Box component="span" title={content} sx={CLIPPED}>
      {content}
    </Box>
  );
}

const CLIPPED = {
  display: "block",
  maxWidth: "20em",
  overflow: "hidden",
  textOverflow: "ellipsis",
  whiteSpace: "nowrap",
} as const;

/** A style's `top`s, at each width (media query) it gives one for. */
interface Tops {
  [key: string]: number | string | Tops;
}

/** The app bar's height at each width, as `top`: its Toolbar takes its height from the
 * theme's toolbar mixin (56px, 48px on a phone held sideways, 64px from `sm` up), so a
 * header row kept in view sits just under it. */
function underBar(mixin: CSSProperties): Tops {
  const tops: Tops = {};
  for (const [key, value] of Object.entries(mixin)) {
    if (
      key === "minHeight" &&
      (typeof value === "number" || typeof value === "string")
    )
      tops.top = value;
    else if (typeof value === "object" && value !== null)
      tops[key] = underBar(value as CSSProperties);
  }
  return tops;
}

/** On a phone the pagination wraps onto a second line rather than run past the screen. Its
 * spacer (`flex: 1 1 100%`) would take a line of its own, so it goes. */
const PHONE_PAGINATION = {
  [`& .${tablePaginationClasses.toolbar}`]: {
    flexWrap: "wrap",
    justifyContent: "flex-end",
    pl: 0,
  },
  [`& .${tablePaginationClasses.spacer}`]: { display: "none" },
  [`& .${tablePaginationClasses.actions}`]: { ml: 1 },
} as const;

export function ModelGrid({
  grid,
  dialog,
  endpoints,
  title,
  apply,
  open,
  shown,
  opened,
  renderers,
  formatters,
  datakey,
  editColumn,
  commands,
  toggled,
  getQuery,
  onApplied,
  actions,
  reload: outside = 0,
  select = true,
  requestHandler,
  searchKey,
  rowCounts,
  onPhrase,
  initialPhrase = "",
  onResult,
  jump,
  source,
  rowCommands,
  childRows,
  override,
  onSaved,
  onSelect,
  rows: reshape,
  groupRow,
  selectable,
  toggleOn,
  addDefaults,
  startAdding,
  card,
}: Props) {
  const t = useTranslations();
  // Below `sm` the rows are cards; the desktop layout is the one compared with stock's.
  const theme = useTheme();
  const phone = !useMediaQuery(theme.breakpoints.up("sm"), {
    defaultMatches: true,
    noSsr: true,
  });
  const [current, setCurrent] = useState(1);
  const [rowCount, setRowCount] = useState(
    rowCounts?.[0] ?? ROW_COUNTS[0] ?? 50,
  );
  // A list seen before this session shows its last answer at once, while it is searched
  // again: the answer kept for exactly the first search's key (first page, no order, the
  // phrase it starts with). A grid with its own `source` keeps nothing.
  const [kept] = useState(() =>
    source
      ? undefined
      : peek<SearchResult>(
          "POST",
          endpoints.search,
          searchCall(
            1,
            rowCount,
            undefined,
            initialPhrase,
            requestHandler,
            searchKey,
          ).key,
        ),
  );
  const [result, setResult] = useState<SearchResult | undefined>(kept);
  // Until the first fresh answer, or failure, the rows shown are the kept ones, which may be
  // gone or changed since: meanwhile nothing acts on them (toggles, deletes, selection).
  const [refreshing, setRefreshing] = useState(kept !== undefined);
  const [sort, setSort] = useState<{ column: string; dir: "asc" | "desc" }>();
  // The page's responseHandler, kept current without searching again when it changes.
  const resultHandler = useRef(onResult);
  useEffect(() => {
    resultHandler.current = onResult;
  }, [onResult]);
  // The page reads the kept answer as it would a fresh one, so what it shows beside the
  // rows matches them; it is told the answer is kept, so it can leave out what acts.
  useEffect(() => {
    if (kept)
      resultHandler.current?.(kept as SearchResult & Record<string, unknown>, {
        kept: true,
      });
  }, [kept]);
  const [typed, setTyped] = useState(initialPhrase);
  // 26.7.10's "Maximize grid": the grid over the whole page, until minimized.
  const [maximized, setMaximized] = useState(false);
  const [phrase, setPhrase] = useState(initialPhrase);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  useEffect(() => onSelect?.([...selected]), [selected, onSelect]);
  const [editing, setEditing] = useState<Editing | undefined>(
    open
      ? { kind: "edit", uuid: open }
      : startAdding
        ? { kind: "add" }
        : undefined,
  );
  const [removing, setRemoving] = useState<{ uuids: string[]; del?: string }>();
  // The rows whose children show, and before a save each row's child count, so the rows
  // whose children grew open once its search answers.
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  const [counted, setCounted] = useState<Map<string, number>>();
  const [applying, setApplying] = useState(false);
  const [failure, setFailure] = useState<string>();
  const [warning, setWarning] = useState<string>();
  const key =
    datakey ??
    grid.fields.find((column) => column.identifier === "true")?.["column-id"] ??
    "uuid";
  const columns = grid.fields.filter((column) => column.visible !== "false");

  // A phrase typed searches a second after the last key, from the first page; nothing typed
  // (the grid just loaded, or the phrase is back to what it was) changes no page.
  useEffect(() => {
    if (typed === phrase) return;
    const timer = setTimeout(() => {
      setPhrase(typed);
      setCurrent(1);
    }, SEARCH_DELAY);
    return () => clearTimeout(timer);
  }, [typed, phrase]);

  // A new jump turns to its row's page; a new page size alone doesn't.
  const [jumped, setJumped] = useState(jump);
  if (jump !== jumped) {
    setJumped(jump);
    if (jump && rowCount > 0)
      setCurrent(Math.floor((jump.row - 1) / rowCount) + 1);
  }

  // Another page, order or search shows other rows; what was selected is no longer seen.
  const [query, setQuery] = useState({ current, rowCount, sort, phrase });
  if (
    query.current !== current ||
    query.rowCount !== rowCount ||
    query.sort !== sort ||
    query.phrase !== phrase
  ) {
    setQuery({ current, rowCount, sort, phrase });
    setSelected(new Set());
  }

  useEffect(() => {
    onPhrase?.(phrase);
  }, [onPhrase, phrase]);

  // The search, asked again on `reload()` and when the page's own `reload` changes.
  const [search, again] = useRequest({
    endpoint: endpoints.search,
    current,
    rowCount,
    sort,
    phrase,
    outside,
    requestHandler,
    searchKey,
    source,
  });
  useEffect(() => {
    const {
      endpoint,
      current,
      rowCount,
      sort,
      phrase,
      requestHandler,
      searchKey,
      source,
    } = search;
    const { request, body, key } = searchCall(
      current,
      rowCount,
      sort,
      phrase,
      requestHandler,
      searchKey,
    );
    const searched = source
      ? source(request)
      : call<SearchResult>("POST", endpoint, body, key);
    searched.then(
      (found) => {
        resultHandler.current?.(
          found as SearchResult & Record<string, unknown>,
          { kept: false },
        );
        setResult(found);
        setRefreshing(false);
        setFailure(undefined);
      },
      (error: unknown) => {
        // Kept rows not yet replaced give way to the failure, as on a first load.
        setResult((shown) => (shown === kept ? undefined : shown));
        setRefreshing(false);
        setFailure(describe(error));
      },
    );
  }, [search, kept]);

  const reload = () => {
    setSelected(new Set());
    again();
  };
  const act = (url: string) =>
    call<unknown>("POST", url, {}).then(reload, (error: unknown) =>
      setFailure(describe(error)),
    );
  const remove = async (uuids: string[], del = endpoints.del) => {
    setRemoving(undefined);
    if (!del) return;
    // command_delete_selected(): one call per item, as without batchDelete.
    for (const uuid of uuids) await act(`${del}${uuid}`);
  };
  const reconfigure = async () => {
    if (!apply) return;
    setWarning(undefined);
    setApplying(true);
    try {
      setWarning(refused(await call<unknown>("POST", apply, {})));
      onApplied?.();
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setApplying(false);
    }
  };

  const answered = result?.rows ?? [];
  const rows = reshape ? reshape(answered) : answered;
  const uuidOf = (row: Row) => shownValue(row, key);
  const childrenOf = (row: Row) => childRows?.(row) ?? [];
  // A save's search: the rows whose children grew open (`expandDataTree()`).
  const [seen, setSeen] = useState(result);
  if (result !== seen) {
    setSeen(result);
    if (counted && result) {
      const before = counted;
      setCounted(undefined);
      const grown = rows
        .filter(
          (row) => childrenOf(row).length > (before.get(uuidOf(row)) ?? 0),
        )
        .map(uuidOf);
      if (grown.length > 0) setExpanded(new Set([...expanded, ...grown]));
    }
  }
  // Each drawn row, children under their open parent.
  const drawn: { row: Row; child: boolean }[] = rows.flatMap((row) => [
    { row, child: false },
    ...(expanded.has(uuidOf(row))
      ? childrenOf(row).map((kid) => ({ row: kid, child: true }))
      : []),
  ]);
  const canSelect = (row: Row) =>
    !groupRow?.(row) && (selectable ? selectable(row) : true);
  const selectableRows = rows.filter(canSelect);
  const allSelected =
    selectableRows.length > 0 &&
    selectableRows.every((row) => selected.has(uuidOf(row)));
  const flipAll = () =>
    setSelected(allSelected ? new Set() : new Set(selectableRows.map(uuidOf)));
  // The header's sort, from a label's click or a phone's chip: by the column, ascending, or
  // descending when it already is.
  const sortBy = (id: string) =>
    setSort(
      sort?.column === id && sort.dir === "asc"
        ? { column: id, dir: "desc" }
        : { column: id, dir: "asc" },
    );
  const header = (column: GridColumn) => {
    const heading = headerLabel(column);
    return column.help ? (
      <Tooltip title={column.help}>
        <span>{heading}</span>
      </Tooltip>
    ) : (
      heading
    );
  };
  const headerLabel = (column: GridColumn) => {
    const id = column["column-id"];
    if (column.sortable === "false") return column.label;
    return (
      <TableSortLabel
        active={sort?.column === id}
        direction={sort?.column === id ? sort.dir : "asc"}
        onClick={() => sortBy(id)}
      >
        {column.label}
      </TableSortLabel>
    );
  };
  const cell = (row: Row, column: GridColumn, child: boolean) => {
    const id = column["column-id"];
    const ends = override?.(row)?.endpoints ?? endpoints;
    if (childRows && id.endsWith("tree")) {
      if (child || childrenOf(row).length === 0) return "";
      const uuid = uuidOf(row);
      const open = expanded.has(uuid);
      const flip = () => {
        const next = new Set(expanded);
        if (!next.delete(uuid)) next.add(uuid);
        setExpanded(next);
      };
      return (
        <IconButton
          size="small"
          aria-label={open ? t("Collapse") : t("Expand")}
          aria-expanded={open}
          onClick={flip}
        >
          {open ? (
            <IndeterminateCheckBoxOutlinedIcon fontSize="small" />
          ) : (
            <AddBoxOutlinedIcon fontSize="small" />
          )}
        </IconButton>
      );
    }
    if (column.formatter === "rowtoggle" && ends.toggle) {
      const url = `${ends.toggle}${uuidOf(row)}`;
      const own = toggled?.(row);
      if (own) {
        const label = own.on ? t("Disable") : t("Enable");
        return (
          <IconButton
            size="small"
            title={label}
            aria-label={label}
            disabled={refreshing}
            onClick={() => void act(`${url}/${own.value}`)}
          >
            <PlayArrowIcon
              fontSize="small"
              color={own.on ? "success" : "disabled"}
            />
          </IconButton>
        );
      }
      const on = toggleOn ? toggleOn(row) : shownValue(row, id) === "1";
      if (on === null) return "";
      // `data-rowtoggle`: the row's switch, as the stock grid's toggle icon is.
      return (
        <span data-rowtoggle="">
          <Checkbox
            size="small"
            checked={on}
            disabled={refreshing}
            slotProps={{ input: { "aria-label": column.label } }}
            onChange={() => void act(url)}
          />
        </span>
      );
    }
    const own = column.formatter && formatters?.[column.formatter];
    if (own) return own(row, column);
    if (column.formatter === "isodatetime")
      return isoDateTime(shownValue(row, id));
    if (column.formatter === "datetime") return dateTime(shownValue(row, id));
    if (column.formatter === "bytes") {
      // byteFormat(value, 2) for a positive value, else nothing.
      const value = Number(row[id]);
      return value > 0 ? byteFormat(value, 2) : "";
    }
    if (column.formatter === "statusled") {
      // A square: red danger, green success, anything else muted.
      const raw = row[id];
      const tone =
        raw === "red"
          ? { color: "error" as const }
          : raw === "green"
            ? { color: "success" as const }
            : { sx: { color: "text.disabled" } };
      return (
        <SquareIcon
          fontSize="small"
          {...tone}
          data-value={raw === "red" || raw === "green" ? raw : "muted"}
        />
      );
    }
    if (column.formatter === "boolean") {
      // `parseInt(value, 2) === 1`: a check, else a cross.
      const raw = row[id];
      const shown =
        typeof raw === "string" || typeof raw === "number" ? String(raw) : "";
      const on = /^\+?0*1(?![01])/.test(shown.trim());
      return on ? (
        <CheckIcon fontSize="small" color="success" data-value="1" />
      ) : (
        <CloseIcon
          fontSize="small"
          sx={{ color: "text.disabled" }}
          data-value="0"
        />
      );
    }
    return decodeEntities(shownValue(row, id));
  };
  // Stock's edit needs the grid's get and set; here, a dialog for the row to open, or the
  // grid's page-drawn row commands (alias_util's Delete) would come with a dead Edit.
  const offered = (row: Row): Command[] =>
    commands?.(row) ??
    (["edit", "copy", "delete"] as Command[]).filter(
      (command) =>
        (command === "edit" && (dialog || override?.(row))) ||
        (command === "copy" && endpoints.add) ||
        (command === "delete" && endpoints.del),
    );
  // A row's commands in the order the desktop draws them, and what each does.
  const commandsOf = (row: Row) => {
    const uuid = uuidOf(row);
    const own = override?.(row);
    const label: Record<Command, string> = {
      edit: own ? own.title : t("Edit"),
      copy: t("Clone"),
      delete: t("Delete"),
    };
    const run: Record<Command, () => void> = {
      edit: () => setEditing({ kind: "edit", uuid, override: own }),
      copy: () => setEditing({ kind: "copy", uuid, override: own }),
      delete: () => setRemoving({ uuids: [uuid], del: own?.endpoints.del }),
    };
    return (["edit", "copy", "delete"] as Command[])
      .filter((command) => offered(row).includes(command))
      .map((command) => ({
        command,
        label: label[command],
        run: run[command],
        // Kept rows may be gone or changed: no delete until the fresh ones are in. Edit and
        // Clone stay, as their dialogs load the record fresh.
        disabled: command === "delete" && refreshing,
      }));
  };
  const addOther = (other: Override) =>
    setEditing({ kind: "add", override: other });
  const flipSelected = (uuid: string) => {
    const next = new Set(selected);
    if (!next.delete(uuid)) next.add(uuid);
    setSelected(next);
  };
  // A grid has its commands column with a dialog, or when the page gives it commands.
  const commanded = Boolean(dialog || commands || rowCommands) && !editColumn;
  // A view's own column with the "commands" formatter is the commands column, as in stock's
  // grid; without one, the commands get a column of their own at the end.
  const commandColumn = commanded
    ? columns.find((column) => column.formatter === "commands")
    : undefined;
  const extraColumn = commanded && !commandColumn;
  const editEnds = editing?.override?.endpoints ?? endpoints;
  const editForm = editing?.override?.dialog ?? dialog;
  const edit = editing && editForm && (
    <EditDialog
      title={editing.override?.title ?? title ?? ""}
      shown={editing.override ? undefined : shown}
      opened={editing.override ? undefined : opened}
      renderers={editing.override ? undefined : renderers}
      defaults={
        editing.kind === "add" && !editing.override ? addDefaults : undefined
      }
      form={editForm}
      get={withQuery(
        editing.kind === "add"
          ? editEnds.get
          : editing.kind === "copy"
            ? `${editEnds.get}${editing.uuid}?fetchmode=copy`
            : `${editEnds.get}${editing.uuid}`,
        editing.override ? editing.override.getQuery : getQuery,
      )}
      save={
        editing.kind === "edit"
          ? `${editEnds.set ?? ""}${editing.uuid}`
          : (editEnds.add ?? "")
      }
      onClose={() => setEditing(undefined)}
      onSaved={(answer) => {
        onSaved?.(answer);
        setEditing(undefined);
        if (childRows)
          setCounted(
            new Map(rows.map((row) => [uuidOf(row), childrenOf(row).length])),
          );
        reload();
      }}
    />
  );
  const searchField = (
    <TextField
      type="search"
      fullWidth={phone}
      size="small"
      placeholder={t("Search")}
      value={typed}
      onChange={(event) => setTyped(event.target.value)}
      slotProps={{
        input: {
          // 26.7.10's clear button, shown while there is something to clear.
          endAdornment:
            typed !== "" ? (
              <IconButton
                size="small"
                aria-label={t("Clear search")}
                onClick={() => {
                  setTyped("");
                  setPhrase("");
                }}
              >
                <CloseIcon fontSize="small" />
              </IconButton>
            ) : undefined,
        },
      }}
    />
  );
  // A phone's cards have no header row: the header's select-all checkbox, in the toolbar.
  const selectAll = select && (
    <FormControlLabel
      sx={{ mx: 0 }}
      label={t("Select All")}
      control={
        <Checkbox
          size="small"
          checked={allSelected}
          disabled={refreshing}
          onChange={flipAll}
        />
      }
    />
  );
  const deleteSelected = select && endpoints.del && (
    <Button
      color="error"
      disabled={refreshing || selected.size === 0}
      onClick={() => setRemoving({ uuids: [...selected] })}
    >
      {t("Delete selected")}
    </Button>
  );
  const addButton = dialog && endpoints.add && (
    <Button
      // Apply is the one primary action of a grid that has it.
      variant={apply ? "outlined" : "contained"}
      fullWidth={phone}
      startIcon={<AddIcon />}
      onClick={() => setEditing({ kind: "add" })}
    >
      {t("Add")}
    </Button>
  );
  const pagination = (
    <TablePagination
      component="div"
      count={result?.total ?? 0}
      page={Math.max(0, current - 1)}
      rowsPerPage={rowCount}
      rowsPerPageOptions={(rowCounts ?? [...ROW_COUNTS, -1]).map((count) =>
        count === -1 ? { label: t("All"), value: -1 } : count,
      )}
      onPageChange={(_, page) => setCurrent(page + 1)}
      onRowsPerPageChange={(event) => {
        setRowCount(Number(event.target.value));
        setCurrent(1);
      }}
      sx={phone ? PHONE_PAGINATION : undefined}
    />
  );
  // A phone's cards have no header row: its sortable columns, as chips that sort as the
  // header's labels do, in a row that scrolls sideways. `data-sort-chip` marks each.
  const sortable = columns.filter(
    (column) => column.sortable !== "false" && column.label !== "",
  );
  const sortChips = sortable.length > 0 && (
    <Stack
      direction="row"
      spacing={1}
      useFlexGap
      sx={{ overflowX: "auto", pb: 0.5, "& > *": { flexShrink: 0 } }}
    >
      {sortable.map((column) => {
        const id = column["column-id"];
        const active = sort?.column === id;
        return (
          <Chip
            key={id}
            data-sort-chip=""
            label={column.label}
            variant={active ? "filled" : "outlined"}
            color={active ? "primary" : "default"}
            aria-pressed={active}
            icon={
              !active ? undefined : sort.dir === "asc" ? (
                <ArrowUpwardIcon />
              ) : (
                <ArrowDownwardIcon />
              )
            }
            onClick={() => sortBy(id)}
            // A full touch target, as the theme makes buttons below `sm`.
            sx={{ height: 44 }}
          />
        );
      })}
    </Stack>
  );
  // The table's box scrolls sideways only while the table is wider than it: a box that
  // scrolls (any overflow but visible) would hold the header row, which otherwise stays in
  // view as the page scrolls. Without a ResizeObserver to watch it, the box scrolls as before.
  const [box, setBox] = useState<HTMLDivElement | null>(null);
  const [scrolls, setScrolls] = useState(true);
  useLayoutEffect(() => {
    if (!box || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() =>
      setScrolls(box.scrollWidth > box.clientWidth),
    );
    observer.observe(box);
    const table = box.querySelector("table");
    if (table) observer.observe(table);
    return () => observer.disconnect();
  }, [box]);
  // Each render too: new rows, columns or an opened row can widen the table before either
  // is seen to resize.
  useLayoutEffect(() => {
    if (!box || typeof ResizeObserver === "undefined") return;
    setScrolls(box.scrollWidth > box.clientWidth);
  });
  // The header cells, kept in view: under the app bar, or at the top of the maximized
  // grid's dialog, which scrolls itself and has no bar. Opaque, so the rows don't show
  // through: the head's tint (theme.tsx) over the paper.
  const tint = alpha(theme.palette.text.primary, 0.04);
  const headCell = scrolls
    ? undefined
    : {
        position: "sticky",
        zIndex: 2,
        backgroundColor: "background.paper",
        backgroundImage: `linear-gradient(${tint}, ${tint})`,
        ...(maximized ? { top: 0 } : underBar(theme.mixins.toolbar)),
      };
  // Each drawn row as a card: the cells the table would show, placed by `cardLayout()`.
  const cardItems = (): CardItem[] => {
    const tree = childRows
      ? columns.find((column) => column["column-id"].endsWith("tree"))
      : undefined;
    const layout = cardLayout(
      columns.filter((column) => column !== tree),
      card,
    );
    return drawn.map(({ row, child }) => {
      const uuid = uuidOf(row);
      const group = groupRow?.(row);
      if (group) return { kind: "group", key: `group-${uuid}`, content: group };
      const offeredHere = commanded
        ? commandsOf(row)
        : editColumn && dialog
          ? commandsOf(row).filter(({ command }) => command === "edit")
          : [];
      return {
        kind: "card",
        key: uuid,
        child,
        lead: tree && cell(row, tree, child),
        title: layout.title && cell(row, layout.title, child),
        status: layout.status && cell(row, layout.status, child),
        rest: layout.rest.map((column) => ({
          key: column["column-id"],
          node: cell(row, column, child),
        })),
        extra: commanded ? rowCommands?.(row, addOther) : undefined,
        commands: offeredHere,
        open: offeredHere.find(({ command }) => command === "edit")?.run,
        select:
          select && canSelect(row)
            ? {
                checked: selected.has(uuid),
                disabled: refreshing,
                onChange: () => flipSelected(uuid),
              }
            : undefined,
      };
    });
  };
  // `data-grid` lets the parity tool's phone check find each grid on a page, and
  // `data-grid-edit` tells a grid with an edit dialog from a read-only one;
  // `data-refreshing` marks kept rows shown while the fresh ones are asked for.
  const body = (
    <Stack
      spacing={2}
      // Gaps rather than margins: the bar below, out of the flow, takes no space.
      useFlexGap
      data-grid=""
      data-grid-edit={dialog || override ? "" : undefined}
      data-refreshing={refreshing ? "" : undefined}
      sx={{ position: "relative" }}
    >
      {refreshing && (
        <LinearProgress
          aria-label={t("Updating")}
          sx={{ position: "absolute", top: 0, left: 0, right: 0, height: 2 }}
        />
      )}
      {phone ? (
        <>
          {searchField}
          {/* Each grid's own Add, in the grid: a page can show several grids at once. */}
          {addButton}
          {(actions || selectAll || deleteSelected) && (
            <Stack
              direction="row"
              spacing={1}
              useFlexGap
              sx={{
                flexWrap: "wrap",
                alignItems: "center",
                // A page's own row of filters (a log's Severity and History) wraps with
                // this one, spaced by gaps rather than its leading margins, and its selects
                // shrink to the screen rather than widen the page.
                "& .MuiStack-root": {
                  flexWrap: "wrap",
                  gap: 1,
                  "& > *": { margin: 0 },
                },
                "& .MuiFormControl-root": { minWidth: 0, maxWidth: "100%" },
              }}
            >
              {selectAll}
              {actions}
              {deleteSelected}
            </Stack>
          )}
        </>
      ) : (
        // The desktop toolbar.
        <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
          {searchField}
          <Box sx={{ flexGrow: 1 }} />
          {actions}
          {deleteSelected}
          {addButton}
          <IconButton
            aria-label={maximized ? t("Minimize grid") : t("Maximize grid")}
            onClick={() => setMaximized(!maximized)}
          >
            {maximized ? <CloseFullscreenIcon /> : <OpenInFullIcon />}
          </IconButton>
        </Stack>
      )}
      {failure && <Failure message={failure} onRetry={reload} />}
      {warning && (
        <Alert severity="warning" onClose={() => setWarning(undefined)}>
          {warning}
        </Alert>
      )}
      {phone ? (
        <>
          {!result && !failure && <Loading rows={3} />}
          {result && rows.length === 0 && <Empty />}
          {drawn.length > 0 && sortChips}
          {drawn.length > 0 && <GridCards items={cardItems()} />}
          {pagination}
        </>
      ) : (
        <TableContainer
          component={Paper}
          variant="outlined"
          ref={setBox}
          sx={{ overflowX: scrolls ? "auto" : "visible" }}
        >
          <Table size="small">
            <TableHead>
              <TableRow>
                {select && (
                  <TableCell padding="checkbox" sx={headCell}>
                    <Checkbox
                      size="small"
                      checked={allSelected}
                      disabled={refreshing}
                      slotProps={{ input: { "aria-label": t("Select all") } }}
                      onChange={flipAll}
                    />
                  </TableCell>
                )}
                {columns.map((column) => (
                  <TableCell key={column["column-id"]} sx={headCell}>
                    {header(column)}
                  </TableCell>
                ))}
                {extraColumn && (
                  <TableCell sx={headCell}>{t("Commands")}</TableCell>
                )}
              </TableRow>
            </TableHead>
            <TableBody>
              {!result && !failure && (
                <TableRow>
                  <TableCell
                    colSpan={
                      columns.length + (extraColumn ? 1 : 0) + (select ? 1 : 0)
                    }
                  >
                    <Loading rows={3} />
                  </TableCell>
                </TableRow>
              )}
              {result && rows.length === 0 && (
                <TableRow>
                  <TableCell
                    colSpan={
                      columns.length + (extraColumn ? 1 : 0) + (select ? 1 : 0)
                    }
                  >
                    {t("No results found")}
                  </TableCell>
                </TableRow>
              )}
              {drawn.map(({ row, child }) => {
                const uuid = uuidOf(row);
                const commandCell = (
                  <TableCell sx={{ whiteSpace: "nowrap" }}>
                    {rowCommands?.(row, addOther)}
                    {commandsOf(row).map(
                      ({ command, label, run, disabled }) => (
                        <IconButton
                          key={command}
                          size="small"
                          aria-label={label}
                          data-command={command}
                          disabled={disabled}
                          onClick={run}
                        >
                          {COMMAND_ICONS[command]}
                        </IconButton>
                      ),
                    )}
                  </TableCell>
                );
                const group = groupRow?.(row);
                if (group)
                  return (
                    <TableRow key={`group-${uuid}`}>
                      <TableCell
                        colSpan={
                          columns.length +
                          (extraColumn ? 1 : 0) +
                          (select ? 1 : 0)
                        }
                      >
                        {group}
                      </TableCell>
                    </TableRow>
                  );
                return (
                  <TableRow key={uuid} hover selected={selected.has(uuid)}>
                    {select && !canSelect(row) && (
                      <TableCell padding="checkbox" />
                    )}
                    {select && canSelect(row) && (
                      <TableCell padding="checkbox">
                        <Checkbox
                          size="small"
                          checked={selected.has(uuid)}
                          disabled={refreshing}
                          slotProps={{ input: { "aria-label": t("Select") } }}
                          onChange={() => flipSelected(uuid)}
                        />
                      </TableCell>
                    )}
                    {columns.map((column) =>
                      column === commandColumn ? (
                        <Fragment key={column["column-id"]}>
                          {commandCell}
                        </Fragment>
                      ) : (
                        <TableCell
                          key={column["column-id"]}
                          sx={child ? { pl: 4, borderBottom: 0 } : undefined}
                        >
                          {editColumn === column["column-id"] && dialog && (
                            <IconButton
                              size="small"
                              aria-label={t("Edit")}
                              data-command="edit"
                              onClick={() => setEditing({ kind: "edit", uuid })}
                            >
                              <EditIcon fontSize="small" />
                            </IconButton>
                          )}
                          {clipped(cell(row, column, child))}
                        </TableCell>
                      ),
                    )}
                    {extraColumn && commandCell}
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
          {pagination}
        </TableContainer>
      )}
      {apply && (
        <Stack direction="row">
          <Button
            variant="contained"
            disabled={applying}
            onClick={() => void reconfigure()}
            endIcon={applying ? <CircularProgress size={16} /> : null}
          >
            {t("Apply")}
          </Button>
        </Stack>
      )}
    </Stack>
  );
  // A phone has no Minimize button, so its grid is never maximized. The dialogs sit beside
  // the switch, not in `body`: crossing `sm` swaps the element around `body`, which would
  // remount an open edit dialog and lose what was typed.
  return (
    <>
      {maximized && !phone ? (
        <Dialog fullScreen open onClose={() => setMaximized(false)}>
          <DialogContent>{body}</DialogContent>
        </Dialog>
      ) : (
        body
      )}
      {edit}
      <Dialog
        open={removing !== undefined}
        onClose={() => setRemoving(undefined)}
      >
        <DialogContent>{t("Remove selected item(s)?")}</DialogContent>
        <DialogActions>
          <Button onClick={() => setRemoving(undefined)}>{t("Cancel")}</Button>
          <Button
            color="error"
            onClick={() =>
              void remove(removing?.uuids ?? [], removing?.del ?? endpoints.del)
            }
          >
            {t("Delete")}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
