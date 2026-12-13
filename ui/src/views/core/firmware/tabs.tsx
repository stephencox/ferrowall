// firmware.volt's Status, Updates, Plugins, Packages and Changelog tabs, as packagesInfo()
// and updateStatus() fill them.
import AddIcon from "@mui/icons-material/Add";
import BalanceIcon from "@mui/icons-material/Balance";
import DeleteIcon from "@mui/icons-material/Delete";
import InfoIcon from "@mui/icons-material/Info";
import LockIcon from "@mui/icons-material/Lock";
import LockOpenIcon from "@mui/icons-material/LockOpen";
import MenuBookIcon from "@mui/icons-material/MenuBook";
import RecyclingIcon from "@mui/icons-material/Recycling";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import IconButton from "@mui/material/IconButton";
import Link from "@mui/material/Link";
import Menu from "@mui/material/Menu";
import MenuItem from "@mui/material/MenuItem";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import Tooltip from "@mui/material/Tooltip";
import { useDeferredValue, useMemo, useState, type ReactNode } from "react";
import type { CardCommand } from "../../../grid/GridCards";
import { decodeEntities } from "../../../html";
import { useTranslations } from "../../../i18n";
import {
  type ListCell,
  type ListColumn,
  ListTable,
} from "../../../table/ListTable";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
  WRAP_HELP,
} from "../../../table/stack";
import type {
  Controller,
  Info,
  Package,
  UpdateList,
  UpdateRow,
} from "./controller";
import { releaseOf } from "./version";

/** A value as jQuery's text() shows it: a list joined with commas. */
function text(value: unknown): string {
  if (typeof value === "string") return decodeEntities(value);
  if (typeof value === "number" || typeof value === "boolean")
    return String(value);
  if (Array.isArray(value)) return value.map(text).join(",");
  return "";
}

function Action({
  title,
  icon,
  onClick,
  disabled,
}: {
  title: string;
  icon: ReactNode;
  onClick: () => void;
  disabled?: boolean;
}) {
  const button = (
    <IconButton
      size="small"
      aria-label={title}
      onClick={onClick}
      disabled={disabled}
    >
      {icon}
    </IconButton>
  );
  // A disabled button fires no events: its tooltip listens on a span around it.
  return (
    <Tooltip title={title}>{disabled ? <span>{button}</span> : button}</Tooltip>
  );
}

/** A dropdown of the status tab: a button and its items. */
function Dropdown({
  label,
  items,
  disabled,
}: {
  label: string;
  items: [string, () => void][];
  disabled?: boolean;
}) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  return (
    <>
      <Button
        variant="outlined"
        disabled={disabled}
        onClick={(event) => setAnchor(event.currentTarget)}
      >
        {label}
      </Button>
      <Menu
        anchorEl={anchor}
        open={anchor !== null}
        onClose={() => setAnchor(null)}
      >
        {items.map(([item, run]) => (
          <MenuItem
            key={item}
            onClick={() => {
              setAnchor(null);
              run();
            }}
          >
            {item}
          </MenuItem>
        ))}
      </Menu>
    </>
  );
}

/** The plugins' conflicts: installed but not configured, or configured but missing. */
export function conflicts(info: Info | undefined) {
  const plugins = info?.plugin ?? [];
  return {
    misconfigured: plugins.some(
      (row) => row.installed === "1" && row.configured === "0",
    ),
    missing: plugins.some(
      (row) => row.installed === "0" && row.configured === "1",
    ),
  };
}

export function StatusTab({
  info,
  kept,
  control,
  logCleared,
  onPlugins,
}: {
  info: Info | undefined;
  /** `info` is a kept answer: the menus drawn from it wait for the fresh one. */
  kept: boolean;
  control: Controller;
  logCleared: boolean;
  onPlugins: () => void;
}) {
  const t = useTranslations();
  const product =
    info && !Array.isArray(info.product)
      ? info.product
      : ({} as Record<string, unknown>);
  const check = product.product_check as
    | { last_check?: string }
    | null
    | undefined;
  const checked = info ? (check ? text(check.last_check) : t("N/A")) : "";
  const license =
    product.product_license && typeof product.product_license === "object"
      ? (product.product_license as Record<string, unknown>)
      : undefined;
  const rows: [string, string][] = [
    [t("Type"), text(product.product_id)],
    [t("Version"), text(product.product_version)],
    [t("Architecture"), text(product.product_arch)],
    [t("Fingerprint"), text(product.product_fingerprint)],
    [t("Mirror"), text(product.product_mirror)],
    [t("Repositories"), text(product.product_repos)],
    [t("Updated on"), text(product.product_time)],
    [t("Checked on"), checked],
  ];
  const { misconfigured, missing } = conflicts(info);
  const audits: [string, () => void][] = [
    [t("Cleanup"), () => control.backend("cleanup")],
    [t("Connectivity"), () => control.backend("connection")],
    [t("Health"), () => control.backend("health")],
    [t("Security"), () => control.backend("audit")],
  ];
  if (product.product_log && !logCleared)
    audits.push([t("Upgrade"), () => control.upgradeLog()]);
  const resolve: [string, () => void][] = [
    [t("View and edit local conflicts"), onPlugins],
  ];
  if (missing)
    resolve.push([
      t("Run the automatic resolver"),
      () => control.backend("syncPlugins"),
    ]);
  resolve.push([
    t("Reset all local conflicts"),
    () => control.backend("resyncPlugins"),
  ]);
  // A phone puts each title above its value, as the settings tab's rows do.
  return (
    <Table size="small" sx={STACKED_TABLE}>
      <TableBody sx={STACKED_BODY}>
        {rows.map(([title, value]) => (
          <TableRow key={title} sx={STACKED_ROW}>
            <TableCell sx={stackedLabel("150px")}>{title}</TableCell>
            <TableCell sx={[STACKED_CELL, WRAP_HELP]}>{value}</TableCell>
          </TableRow>
        ))}
        {license?.valid_to !== undefined && (
          <TableRow sx={STACKED_ROW}>
            <TableCell sx={stackedLabel("150px")}>
              {t("Licensed until")}
            </TableCell>
            <TableCell sx={[STACKED_CELL, WRAP_HELP]}>
              {text(license.valid_to)}
            </TableCell>
          </TableRow>
        )}
        <TableRow sx={STACKED_ROW}>
          {/* The buttons have no title: a phone leaves the empty cell out. */}
          <TableCell sx={{ display: { xs: "none", md: "table-cell" } }} />
          <TableCell sx={STACKED_CELL}>
            <Stack
              direction="row"
              spacing={1}
              useFlexGap
              sx={{ flexWrap: "wrap" }}
            >
              <Button
                variant="contained"
                onClick={() => control.backend("check")}
              >
                {t("Check for updates")}
              </Button>
              {info && (
                <Dropdown
                  label={t("Run an audit")}
                  items={audits}
                  disabled={kept}
                />
              )}
              {(misconfigured || missing) && (
                <Dropdown
                  label={t("Resolve plugin conflicts")}
                  items={resolve}
                  disabled={kept}
                />
              )}
            </Stack>
          </TableCell>
        </TableRow>
      </TableBody>
    </Table>
  );
}

/** A row's command: an icon button on a desktop, an Actions menu item on a phone. */
interface RowAction {
  command: string;
  title: string;
  icon: ReactNode;
  run: () => void;
  /** Shown but not offered: an install, removal or lock while the rows are kept ones. */
  disabled?: boolean;
}

/** The commands column: the desktop draws its icons; a phone's card has them in its
 * Actions menu. */
function actionColumn<T>(
  actions: (row: T) => RowAction[],
  cellProps?: ListColumn<T>["cellProps"],
): ListColumn<T> {
  return {
    id: "commands",
    header: null,
    cellProps,
    card: "hide",
    cell: (row) =>
      actions(row).map(({ command, title, icon, run, disabled }) => (
        <Action
          key={command}
          title={title}
          icon={icon}
          onClick={run}
          disabled={disabled}
        />
      )),
  };
}

const commandsOf =
  <T,>(actions: (row: T) => RowAction[]) =>
  (row: T): CardCommand[] =>
    actions(row).map(({ command, title, run, disabled }) => ({
      command,
      label: title,
      run,
      disabled,
    }));

/** A link showing the rest of a list, as the page's `href="#"` links do. */
function MoreLink({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <Link
      href="#"
      onClick={(event) => {
        event.preventDefault();
        onClick();
      }}
    >
      {label}
    </Link>
  );
}

const UPDATE_WIDTH = { sx: { width: "20%" } };

export function UpdatesTab({
  log,
  list,
  kept,
  control,
}: {
  log: string | null;
  list: UpdateList | undefined;
  /** The info shown is a kept answer: the buttons wait for the fresh one. */
  kept: boolean;
  control: Controller;
}) {
  const t = useTranslations();
  if (list) {
    const columns = (
      [
        ["name", t("Package name")],
        ["old", t("Current version")],
        ["new", t("New version")],
        ["reason", t("Required action")],
        ["repository", t("Repository")],
      ] as const
    ).map(
      ([id, header]): ListColumn<UpdateRow> => ({
        id,
        header,
        headerProps: UPDATE_WIDTH,
        card: id === "old" || id === "new" ? "labelled" : undefined,
        cell: (row) => text(row[id]),
      }),
    );
    const buttons = (
      <Stack direction="row" spacing={1}>
        {list.major ? (
          <Button
            variant="contained"
            color="warning"
            disabled={kept}
            onClick={() => control.upgrade(true)}
          >
            {t("Upgrade")}
          </Button>
        ) : (
          <Button
            variant="contained"
            color="info"
            disabled={kept}
            onClick={() => control.upgrade(false)}
          >
            {t("Update")}
          </Button>
        )}
        <Button disabled={kept} onClick={() => control.cancel()}>
          {t("Cancel")}
        </Button>
      </Stack>
    );
    return (
      <ListTable
        size="small"
        columns={columns}
        rows={list.rows}
        rowKey={(row) => row.name}
        footer={[
          [
            { node: null },
            { node: buttons },
            {
              node: <strong>{text(list.message)}</strong>,
              props: { colSpan: 2 },
            },
            { node: null },
          ],
        ]}
      />
    );
  }
  const output = log === null ? t("No previous action log found.") : text(log);
  return (
    <Stack spacing={1}>
      <TextField
        multiline
        rows={20}
        value={output}
        slotProps={{
          htmlInput: {
            readOnly: true,
            "aria-label": t("Output"),
            style: { fontFamily: "monospace" },
          },
        }}
      />
      <Box>
        {t(
          "Output shown here for diagnostic purposes. There is no general need for manual system intervention.",
        )}{" "}
        <Link
          component="button"
          onClick={() => void navigator.clipboard?.writeText(output)}
        >
          {t("Click here to copy to clipboard.")}
        </Link>
      </Box>
    </Stack>
  );
}

/** generic_search(): a row shows when the search is empty or found in its text. */
const matches = (search: string, cells: string[]) =>
  search === "" || cells.join(",").toLowerCase().includes(search.toLowerCase());

/** generic_search()'s field, heading the name column (and above a phone's cards). */
function SearchField({
  search,
  onSearch,
}: {
  search: string;
  onSearch: (search: string) => void;
}) {
  const t = useTranslations();
  return (
    <TextField
      size="small"
      placeholder={t("Name")}
      value={search}
      onChange={(event) => onSearch(event.target.value)}
      slotProps={{ htmlInput: { autoComplete: "off" } }}
    />
  );
}

/** A searched list's row: its package and its cells' texts, in column order. */
interface Listed {
  row: Package;
  cells: string[];
}

/** A searched list's text columns, the search field heading the first. */
function textColumns(
  headers: ReactNode[],
  draw: (listed: Listed, value: string) => ReactNode,
): ListColumn<Listed>[] {
  return headers.map((header, at) => ({
    id: `text-${String(at)}`,
    header,
    cell: (listed) => draw(listed, listed.cells[at] ?? ""),
  }));
}

const NOWRAP = { sx: { whiteSpace: "nowrap" } };

/** A plugin's state after its name, and whether it shows bold (or red). */
function pluginState(row: Package, t: (text: string) => string) {
  if (row.installed === "1" && row.configured === "0")
    return { status: ` (${t("misconfigured")})`, bold: true, danger: false };
  if (row.installed === "0" && row.configured === "1")
    return { status: ` (${t("missing")})`, bold: true, danger: true };
  if (row.installed === "1")
    return {
      status: ` (${row.provided === "0" ? t("orphaned") : t("installed")})`,
      bold: true,
      danger: false,
    };
  return { status: "", bold: false, danger: false };
}

/** Tier 1 and 2 plugins, and any installed or configured, show before the community's. */
const supported = (row: Package) =>
  ["1", "2"].includes(row.tier ?? "") ||
  row.installed === "1" ||
  row.configured === "1";

export function PluginsTab({
  info,
  kept,
  control,
  search,
  onSearch,
  full,
  onFull,
}: {
  info: Info | undefined;
  /** `info` is a kept answer: installs and removals wait for the fresh one. */
  kept: boolean;
  control: Controller;
  search: string;
  onSearch: (search: string) => void;
  full: boolean;
  onFull: () => void;
}) {
  const t = useTranslations();
  const plugins = info?.plugin ?? [];
  const provided = plugins.filter((row) => row.provided === "1").length;
  const more = t("Click to view the community plugins.");
  const shown = plugins
    .map((row) => ({
      row,
      cells: [
        text(row.name) + pluginState(row, t).status,
        text(row.version),
        text(row.flatsize),
        text(row.tier),
        text(row.repository),
        text(row.comment),
      ],
    }))
    .filter(
      ({ row, cells }) => (supported(row) || full) && matches(search, cells),
    );
  const mark = ({ row }: Listed, value: string) => {
    const state = pluginState(row, t);
    return !state.bold ? (
      value
    ) : state.danger ? (
      <Box component="span" sx={{ color: "error.main" }}>
        <b>{value}</b>
      </Box>
    ) : (
      <b>{value}</b>
    );
  };
  const actions = ({ row }: Listed): RowAction[] => [
    {
      command: "info",
      title: t("Info"),
      icon: <InfoIcon fontSize="small" />,
      run: () => control.details(row.name),
    },
    row.installed === "1"
      ? {
          command: "remove",
          title: t("Remove"),
          icon: <DeleteIcon fontSize="small" />,
          run: () => control.remove(row.name),
          disabled: kept,
        }
      : {
          command: "install",
          title: t("Install"),
          icon: <AddIcon fontSize="small" />,
          run: () => control.install(row.name, row.repository),
          disabled: kept,
        },
  ];
  const field = <SearchField search={search} onSearch={onSearch} />;
  const tail: ListCell[][] = [];
  if (info && provided === 0)
    tail.push([
      {
        node: t("Check for updates to view available plugins."),
        props: { colSpan: 7 },
      },
    ]);
  if (info && provided > 0 && !full && matches(search, [more]))
    tail.push([
      {
        node: <MoreLink label={more} onClick={onFull} />,
        props: { colSpan: 7 },
      },
    ]);
  return (
    <ListTable
      size="small"
      columns={[
        ...textColumns(
          [
            field,
            t("Version"),
            t("Size"),
            t("Tier"),
            t("Repository"),
            t("Comment"),
          ],
          mark,
        ),
        actionColumn(actions, NOWRAP),
      ]}
      rows={shown}
      rowKey={({ row }) => row.name}
      commands={commandsOf(actions)}
      phoneHead={field}
      tail={tail}
    />
  );
}

const NO_PACKAGES: Package[] = [];

export function PackagesTab({
  info,
  kept,
  control,
  search,
  onSearch,
}: {
  info: Info | undefined;
  /** `info` is a kept answer: reinstalls and locks wait for the fresh one. */
  kept: boolean;
  control: Controller;
  search: string;
  onSearch: (search: string) => void;
}) {
  const t = useTranslations();
  const installed = useMemo(() => {
    const found = (info?.package ?? []).filter((row) => row.installed === "1");
    return found.length > 0 ? found : NO_PACKAGES;
  }, [info]);
  // A box has hundreds of packages: the tab's frame shows first, its rows after. Only that
  // first draw waits; once drawn, a refreshed list shows at once, so no row's command is
  // drawn from the list before it (a Lock that should be Unlock). No packages is NO_PACKAGES,
  // so rows that arrive after the tab opened are a first draw too.
  const deferred = useDeferredValue(installed, NO_PACKAGES);
  const drawn = deferred === NO_PACKAGES ? deferred : installed;
  const shown = drawn
    .map((row) => ({
      row,
      cells: [
        text(row.name),
        text(row.version),
        text(row.flatsize),
        text(row.repository),
        text(row.license),
        text(row.comment),
      ],
    }))
    .filter(({ cells }) => matches(search, cells));
  const actions = ({ row }: Listed): RowAction[] => [
    {
      command: "license",
      title: t("License"),
      icon: <BalanceIcon fontSize="small" />,
      run: () => control.license(row.name),
    },
    {
      command: "reinstall",
      title: t("Reinstall"),
      icon: <RecyclingIcon fontSize="small" />,
      run: () => control.reinstall(row.name),
      disabled: kept,
    },
    row.locked === "1"
      ? {
          command: "unlock",
          title: t("Unlock"),
          icon: <LockIcon fontSize="small" />,
          run: () => control.backend(`unlock/${row.name}`),
          disabled: kept,
        }
      : {
          command: "lock",
          title: t("Lock"),
          icon: <LockOpenIcon fontSize="small" />,
          run: () => control.backend(`lock/${row.name}`),
          disabled: kept,
        },
  ];
  const field = <SearchField search={search} onSearch={onSearch} />;
  return (
    <ListTable
      size="small"
      columns={[
        ...textColumns(
          [
            field,
            t("Version"),
            t("Size"),
            t("Repository"),
            t("License"),
            t("Comment"),
          ],
          (_, value) => value,
        ),
        actionColumn(actions, NOWRAP),
      ]}
      rows={shown}
      rowKey={({ row }) => row.name}
      commands={commandsOf(actions)}
      phoneHead={field}
      empty={
        info && installed.length === 0
          ? t("No packages were found on your system. Please call for help.")
          : undefined
      }
    />
  );
}

/** The changelogs shown before the rest is asked for. */
const CHANGELOG_MAX = 15;

type Changelog = Info["changelog"][number];

export function ChangelogTab({
  info,
  control,
  full,
  onFull,
}: {
  info: Info | undefined;
  control: Controller;
  full: boolean;
  onFull: () => void;
}) {
  const t = useTranslations();
  if (!info) return null;
  const installed = releaseOf(info.product_version);
  const max = full ? 9999 : CHANGELOG_MAX;
  const bold = (row: Changelog, value: string) =>
    installed === row.version ? <b>{value}</b> : value;
  const actions = (row: Changelog): RowAction[] => [
    {
      command: "view",
      title: t("View"),
      icon: <MenuBookIcon fontSize="small" />,
      run: () => control.changelog(row.version),
    },
  ];
  return (
    <ListTable
      size="small"
      columns={[
        {
          id: "version",
          header: t("Version"),
          cell: (row) =>
            bold(
              row,
              text(row.version) +
                (installed === row.version ? ` (${t("installed")})` : ""),
            ),
        },
        {
          id: "date",
          header: t("Date"),
          cell: (row) => bold(row, text(row.date)),
        },
        actionColumn(actions),
      ]}
      rows={info.changelog.slice(0, max)}
      rowKey={(row) => row.version}
      commands={commandsOf(actions)}
      empty={
        info.changelog.length === 0
          ? t("Check for updates to view changelog history.")
          : undefined
      }
      tail={
        info.changelog.length > max
          ? [
              [
                {
                  node: (
                    <MoreLink
                      label={t("Click to view full changelog history.")}
                      onClick={onFull}
                    />
                  ),
                  props: { colSpan: 3 },
                },
              ],
            ]
          : undefined
      }
    />
  );
}
