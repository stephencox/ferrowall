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
import TableFooter from "@mui/material/TableFooter";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import Tooltip from "@mui/material/Tooltip";
import { useState, type ReactNode } from "react";
import { decodeEntities } from "../../../html";
import { useTranslations } from "../../../i18n";
import type { Controller, Info, Package, UpdateList } from "./controller";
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
}: {
  title: string;
  icon: ReactNode;
  onClick: () => void;
}) {
  return (
    <Tooltip title={title}>
      <IconButton size="small" aria-label={title} onClick={onClick}>
        {icon}
      </IconButton>
    </Tooltip>
  );
}

/** A dropdown of the status tab: a button and its items. */
function Dropdown({
  label,
  items,
}: {
  label: string;
  items: [string, () => void][];
}) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  return (
    <>
      <Button
        variant="outlined"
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
  control,
  logCleared,
  onPlugins,
}: {
  info: Info | undefined;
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
  return (
    <Table size="small">
      <TableBody>
        {rows.map(([title, value]) => (
          <TableRow key={title}>
            <TableCell sx={{ width: 150 }}>{title}</TableCell>
            <TableCell>{value}</TableCell>
          </TableRow>
        ))}
        {license?.valid_to !== undefined && (
          <TableRow>
            <TableCell sx={{ width: 150 }}>{t("Licensed until")}</TableCell>
            <TableCell>{text(license.valid_to)}</TableCell>
          </TableRow>
        )}
        <TableRow>
          <TableCell />
          <TableCell>
            <Stack direction="row" spacing={1}>
              <Button
                variant="contained"
                onClick={() => control.backend("check")}
              >
                {t("Check for updates")}
              </Button>
              {info && <Dropdown label={t("Run an audit")} items={audits} />}
              {(misconfigured || missing) && (
                <Dropdown
                  label={t("Resolve plugin conflicts")}
                  items={resolve}
                />
              )}
            </Stack>
          </TableCell>
        </TableRow>
      </TableBody>
    </Table>
  );
}

export function UpdatesTab({
  log,
  list,
  control,
}: {
  log: string | null;
  list: UpdateList | undefined;
  control: Controller;
}) {
  const t = useTranslations();
  if (list) {
    return (
      <Table size="small">
        <TableHead>
          <TableRow>
            {[
              t("Package name"),
              t("Current version"),
              t("New version"),
              t("Required action"),
              t("Repository"),
            ].map((heading) => (
              <TableCell key={heading} sx={{ width: "20%" }}>
                {heading}
              </TableCell>
            ))}
          </TableRow>
        </TableHead>
        <TableBody>
          {list.rows.map((row) => (
            <TableRow key={row.name}>
              <TableCell>{text(row.name)}</TableCell>
              <TableCell>{text(row.old)}</TableCell>
              <TableCell>{text(row.new)}</TableCell>
              <TableCell>{text(row.reason)}</TableCell>
              <TableCell>{text(row.repository)}</TableCell>
            </TableRow>
          ))}
        </TableBody>
        <TableFooter>
          <TableRow>
            <TableCell />
            <TableCell>
              <Stack direction="row" spacing={1}>
                {list.major ? (
                  <Button
                    variant="contained"
                    color="warning"
                    onClick={() => control.upgrade(true)}
                  >
                    {t("Upgrade")}
                  </Button>
                ) : (
                  <Button
                    variant="contained"
                    color="info"
                    onClick={() => control.upgrade(false)}
                  >
                    {t("Update")}
                  </Button>
                )}
                <Button onClick={() => control.cancel()}>{t("Cancel")}</Button>
              </Stack>
            </TableCell>
            <TableCell colSpan={2}>
              <strong>{text(list.message)}</strong>
            </TableCell>
            <TableCell />
          </TableRow>
        </TableFooter>
      </Table>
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

function SearchHeading({
  search,
  onSearch,
  rest,
}: {
  search: string;
  onSearch: (search: string) => void;
  rest: string[];
}) {
  const t = useTranslations();
  return (
    <TableHead>
      <TableRow>
        <TableCell>
          <TextField
            size="small"
            placeholder={t("Name")}
            value={search}
            onChange={(event) => onSearch(event.target.value)}
            slotProps={{ htmlInput: { autoComplete: "off" } }}
          />
        </TableCell>
        {rest.map((heading) => (
          <TableCell key={heading}>{heading}</TableCell>
        ))}
        <TableCell />
      </TableRow>
    </TableHead>
  );
}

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

export function PluginsTab({
  info,
  control,
  search,
  onSearch,
  full,
  onFull,
}: {
  info: Info | undefined;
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
  return (
    <Table size="small">
      <SearchHeading
        search={search}
        onSearch={onSearch}
        rest={[
          t("Version"),
          t("Size"),
          t("Tier"),
          t("Repository"),
          t("Comment"),
        ]}
      />
      <TableBody>
        {plugins.map((row) => {
          const state = pluginState(row, t);
          const supported =
            ["1", "2"].includes(row.tier ?? "") ||
            row.installed === "1" ||
            row.configured === "1";
          const columns = {
            name: text(row.name) + state.status,
            version: text(row.version),
            size: text(row.flatsize),
            tier: text(row.tier),
            repository: text(row.repository),
            comment: text(row.comment),
          };
          const cells = Object.values(columns);
          const shown = (supported || full) && matches(search, cells);
          const mark = (value: string) =>
            !state.bold ? (
              value
            ) : state.danger ? (
              <Box component="span" sx={{ color: "error.main" }}>
                <b>{value}</b>
              </Box>
            ) : (
              <b>{value}</b>
            );
          return (
            <TableRow
              key={row.name}
              sx={shown ? undefined : { display: "none" }}
            >
              {Object.entries(columns).map(([column, cell]) => (
                <TableCell key={column}>{mark(cell)}</TableCell>
              ))}
              <TableCell sx={{ whiteSpace: "nowrap" }}>
                <Action
                  title={t("Info")}
                  icon={<InfoIcon fontSize="small" />}
                  onClick={() => control.details(row.name)}
                />
                {row.installed === "1" ? (
                  <Action
                    title={t("Remove")}
                    icon={<DeleteIcon fontSize="small" />}
                    onClick={() => control.remove(row.name)}
                  />
                ) : (
                  <Action
                    title={t("Install")}
                    icon={<AddIcon fontSize="small" />}
                    onClick={() => control.install(row.name, row.repository)}
                  />
                )}
              </TableCell>
            </TableRow>
          );
        })}
        {info && provided === 0 && (
          <TableRow>
            <TableCell colSpan={7}>
              {t("Check for updates to view available plugins.")}
            </TableCell>
          </TableRow>
        )}
        {info && provided > 0 && !full && matches(search, [more]) && (
          <TableRow>
            <TableCell colSpan={7}>
              <Link
                href="#"
                onClick={(event) => {
                  event.preventDefault();
                  onFull();
                }}
              >
                {more}
              </Link>
            </TableCell>
          </TableRow>
        )}
      </TableBody>
    </Table>
  );
}

export function PackagesTab({
  info,
  control,
  search,
  onSearch,
}: {
  info: Info | undefined;
  control: Controller;
  search: string;
  onSearch: (search: string) => void;
}) {
  const t = useTranslations();
  const installed = (info?.package ?? []).filter(
    (row) => row.installed === "1",
  );
  return (
    <Table size="small">
      <SearchHeading
        search={search}
        onSearch={onSearch}
        rest={[
          t("Version"),
          t("Size"),
          t("Repository"),
          t("License"),
          t("Comment"),
        ]}
      />
      <TableBody>
        {installed.map((row) => {
          const columns = {
            name: text(row.name),
            version: text(row.version),
            size: text(row.flatsize),
            repository: text(row.repository),
            license: text(row.license),
            comment: text(row.comment),
          };
          const cells = Object.values(columns);
          return (
            <TableRow
              key={row.name}
              sx={matches(search, cells) ? undefined : { display: "none" }}
            >
              {Object.entries(columns).map(([column, cell]) => (
                <TableCell key={column}>{cell}</TableCell>
              ))}
              <TableCell sx={{ whiteSpace: "nowrap" }}>
                <Action
                  title={t("License")}
                  icon={<BalanceIcon fontSize="small" />}
                  onClick={() => control.license(row.name)}
                />
                <Action
                  title={t("Reinstall")}
                  icon={<RecyclingIcon fontSize="small" />}
                  onClick={() => control.reinstall(row.name)}
                />
                {row.locked === "1" ? (
                  <Action
                    title={t("Unlock")}
                    icon={<LockIcon fontSize="small" />}
                    onClick={() => control.backend(`unlock/${row.name}`)}
                  />
                ) : (
                  <Action
                    title={t("Lock")}
                    icon={<LockOpenIcon fontSize="small" />}
                    onClick={() => control.backend(`lock/${row.name}`)}
                  />
                )}
              </TableCell>
            </TableRow>
          );
        })}
        {info && installed.length === 0 && (
          <TableRow>
            <TableCell colSpan={7}>
              {t(
                "No packages were found on your system. Please call for help.",
              )}
            </TableCell>
          </TableRow>
        )}
      </TableBody>
    </Table>
  );
}

/** The changelogs shown before the rest is asked for. */
const CHANGELOG_MAX = 15;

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
  return (
    <Table size="small">
      <TableHead>
        <TableRow>
          <TableCell>{t("Version")}</TableCell>
          <TableCell>{t("Date")}</TableCell>
          <TableCell />
        </TableRow>
      </TableHead>
      <TableBody>
        {info.changelog.map((row, index) => {
          const bold = installed === row.version;
          const version =
            text(row.version) + (bold ? ` (${t("installed")})` : "");
          return (
            <TableRow
              key={row.version}
              sx={index + 1 > max ? { display: "none" } : undefined}
            >
              <TableCell>{bold ? <b>{version}</b> : version}</TableCell>
              <TableCell>
                {bold ? <b>{text(row.date)}</b> : text(row.date)}
              </TableCell>
              <TableCell>
                <Action
                  title={t("View")}
                  icon={<MenuBookIcon fontSize="small" />}
                  onClick={() => control.changelog(row.version)}
                />
              </TableCell>
            </TableRow>
          );
        })}
        {info.changelog.length === 0 && (
          <TableRow>
            <TableCell colSpan={3}>
              {t("Check for updates to view changelog history.")}
            </TableCell>
          </TableRow>
        )}
        {info.changelog.length > max && (
          <TableRow>
            <TableCell colSpan={3}>
              <Link
                href="#"
                onClick={(event) => {
                  event.preventDefault();
                  onFull();
                }}
              >
                {t("Click to view full changelog history.")}
              </Link>
            </TableCell>
          </TableRow>
        )}
      </TableBody>
    </Table>
  );
}
