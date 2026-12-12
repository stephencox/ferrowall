// The sidebar menu: the user's visible tree (views/layouts/default.volt's navigation), with
// the Favorites section opnsense_favorites.js fills: each favourite that is a link drawn in
// the menu, named by its path, in menu order.
import AccountTreeIcon from "@mui/icons-material/AccountTree";
import AreaChartIcon from "@mui/icons-material/AreaChart";
import ExpandLessIcon from "@mui/icons-material/ExpandLess";
import ExpandMoreIcon from "@mui/icons-material/ExpandMore";
import ExtensionIcon from "@mui/icons-material/Extension";
import HelpIcon from "@mui/icons-material/Help";
import LaptopIcon from "@mui/icons-material/Laptop";
import LocalFireDepartmentIcon from "@mui/icons-material/LocalFireDepartment";
import OpenInNewIcon from "@mui/icons-material/OpenInNew";
import PowerIcon from "@mui/icons-material/Power";
import PublicIcon from "@mui/icons-material/Public";
import SettingsIcon from "@mui/icons-material/Settings";
import StarIcon from "@mui/icons-material/Star";
import StorageIcon from "@mui/icons-material/Storage";
import Collapse from "@mui/material/Collapse";
import List from "@mui/material/List";
import ListItemButton from "@mui/material/ListItemButton";
import ListItemIcon from "@mui/material/ListItemIcon";
import ListItemText from "@mui/material/ListItemText";
import {
  useEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
} from "react";
import { destination, navigate } from "../navigation";
import { preloadPage, type Pages } from "../pages";
import { SIDEBAR } from "../theme";
import { drawnLinks, isSection } from "./menu";
import type { MenuEntry, ShellFacts } from "./types";

/** An item's hover and keyboard focus on the dark sidebar, in both modes. */
const ITEM = {
  "&:hover": { backgroundColor: SIDEBAR.hover },
  "&.Mui-focusVisible": {
    backgroundColor: SIDEBAR.hover,
    outline: `2px solid ${SIDEBAR.focus}`,
    outlineOffset: -2,
  },
};

/** The stock menu's Font Awesome classes for its sections, as MUI icons. */
const ICONS: Record<string, ReactNode> = {
  "fa fa-laptop": <LaptopIcon />,
  "fa fa-area-chart": <AreaChartIcon />,
  "fa fa-server": <StorageIcon />,
  "fa fa-sitemap": <AccountTreeIcon />,
  "fa fa-fire": <LocalFireDepartmentIcon />,
  "fa fa-globe": <PublicIcon />,
  "fa fa-cog": <SettingsIcon />,
  "fa fa-plug": <PowerIcon />,
  "fa fa-support": <HelpIcon />,
  "fa fa-star": <StarIcon />,
};

interface Props {
  entries: MenuEntry[];
  trail: MenuEntry[];
  shell: ShellFacts;
  pages: Pages;
}

export function Menu({
  entries,
  favorites,
  ...rest
}: Props & { favorites: string[] }) {
  return (
    <nav aria-label="Menu">
      <List dense disablePadding>
        {entries.map((entry) =>
          entry.Id === "Favorites" ? (
            <Favorites
              key={entry.Id}
              entry={entry}
              entries={entries}
              favorites={favorites}
              {...rest}
            />
          ) : (
            <Item key={entry.Id} entry={entry} depth={0} {...rest} />
          ),
        )}
      </List>
    </nav>
  );
}

/** The Favorites section, drawn whatever the ACL says of its own items, hidden when none of
 * the favourites is a link the menu draws. */
function Favorites({
  entry,
  entries,
  favorites,
  shell,
  pages,
}: Omit<Props, "trail"> & { entry: MenuEntry; favorites: string[] }) {
  const [open, setOpen] = useState(false);
  const links = drawnLinks(entries).filter((link) =>
    favorites.includes(link.entry.Url),
  );
  if (links.length === 0) return null;
  return (
    <>
      <ListItemButton
        sx={{ ...ITEM, pl: 2, color: SIDEBAR.text }}
        aria-expanded={open}
        data-menu-section
        onClick={() => setOpen(!open)}
      >
        <ListItemIcon sx={{ minWidth: 36, color: "inherit" }}>
          {ICONS[entry.CssClass] ?? <StarIcon />}
        </ListItemIcon>
        <ListItemText primary={entry.VisibleName} />
        {open ? <ExpandLessIcon /> : <ExpandMoreIcon />}
      </ListItemButton>
      <Collapse in={open}>
        <List dense disablePadding data-menu-favorites>
          {links.map((link) => (
            <Link
              key={link.entry.Url}
              entry={link.entry}
              name={link.breadcrumb}
              depth={1}
              selected={false}
              shell={shell}
              pages={pages}
              onOpen={() => setOpen(false)}
            />
          ))}
        </List>
      </Collapse>
    </>
  );
}

function Item({
  entry,
  depth,
  ...rest
}: Omit<Props, "entries"> & { entry: MenuEntry; depth: number }) {
  const { trail, shell, pages } = rest;
  const [toggled, setToggled] = useState<boolean | null>(null);
  // The server says what shows: a link the user may open, or that is external, and a
  // section holding one.
  if (!entry.isVisible) return null;
  const indent = { pl: 2 + depth * 2 };
  // A top-level section's icon; a plugin's class the map doesn't know gets a plugin icon, so
  // its name lines up with the others.
  const icon =
    depth === 0 ? (
      <ListItemIcon sx={{ minWidth: 36, color: "inherit" }}>
        {ICONS[entry.CssClass] ?? <ExtensionIcon />}
      </ListItemIcon>
    ) : null;
  if (isSection(entry, depth)) {
    const open = toggled ?? trail.includes(entry);
    return (
      <>
        <ListItemButton
          sx={{ ...ITEM, ...indent, color: SIDEBAR.text }}
          aria-expanded={open}
          data-menu-section
          onClick={() => setToggled(!open)}
        >
          {icon}
          <ListItemText primary={entry.VisibleName} />
          {open ? <ExpandLessIcon /> : <ExpandMoreIcon />}
        </ListItemButton>
        <Collapse in={open}>
          <List dense disablePadding data-menu-children>
            {entry.Children.map((child) => (
              <Item key={child.Id} entry={child} depth={depth + 1} {...rest} />
            ))}
          </List>
        </Collapse>
      </>
    );
  }
  return (
    <Link
      entry={entry}
      name={entry.VisibleName}
      depth={depth}
      icon={icon}
      selected={trail.at(-1) === entry}
      shell={shell}
      pages={pages}
    />
  );
}

/** How long the pointer rests on a link before its page's code is fetched. */
const PREFETCH_DELAY_MS = 100;

/** A menu link: a page opened in place, else the PHP GUI's or an external page in a new
 * tab. */
function Link({
  entry,
  name,
  depth,
  icon,
  selected,
  shell,
  pages,
  onOpen,
}: {
  entry: MenuEntry;
  name: string;
  depth: number;
  icon?: ReactNode;
  selected: boolean;
  shell: ShellFacts;
  pages: Pages;
  onOpen?: () => void;
}) {
  const target = destination(entry.Url, shell, pages);
  const pending = useRef<number>(undefined);
  const cancelPrefetch = () => {
    window.clearTimeout(pending.current);
    pending.current = undefined;
  };
  useEffect(
    () => () => {
      window.clearTimeout(pending.current);
    },
    [],
  );
  const prefetch = () => {
    if (target.kind === "page")
      preloadPage(target.path.split("?")[0] ?? "", pages);
  };
  const href =
    target.kind === "page"
      ? target.tab
        ? `${target.path}#${target.tab}`
        : target.path
      : target.url;
  return (
    <ListItemButton
      component="a"
      href={href}
      sx={{
        ...ITEM,
        pl: 2 + depth * 2,
        color: selected ? SIDEBAR.active : SIDEBAR.text,
        borderLeft: "3px solid transparent",
        "&.Mui-selected": {
          borderLeftColor: SIDEBAR.activeBar,
          backgroundColor: SIDEBAR.selectedBg,
        },
        "&.Mui-selected:hover, &.Mui-selected.Mui-focusVisible": {
          backgroundColor: SIDEBAR.selectedBg,
        },
      }}
      selected={selected}
      aria-current={selected ? "page" : undefined}
      data-menu-url={entry.Url}
      {...((target.kind === "php" || target.kind === "external") && {
        target: "_blank",
        rel: "noopener noreferrer",
      })}
      onMouseEnter={() => {
        cancelPrefetch();
        pending.current = window.setTimeout(prefetch, PREFETCH_DELAY_MS);
      }}
      onMouseLeave={cancelPrefetch}
      onFocus={prefetch}
      onClick={(event: MouseEvent) => {
        onOpen?.();
        if (target.kind !== "page") return;
        event.preventDefault();
        navigate(target.path, target.tab);
      }}
    >
      {icon}
      <ListItemText primary={name} />
      {(target.kind === "php" || target.kind === "external") && (
        <OpenInNewIcon fontSize="small" sx={{ opacity: 0.6 }} />
      )}
    </ListItemButton>
  );
}
