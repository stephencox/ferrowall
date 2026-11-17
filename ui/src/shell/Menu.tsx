// The sidebar menu: the user's visible tree (views/layouts/default.volt's navigation).
import AccountTreeIcon from "@mui/icons-material/AccountTree";
import AreaChartIcon from "@mui/icons-material/AreaChart";
import ExpandLessIcon from "@mui/icons-material/ExpandLess";
import ExpandMoreIcon from "@mui/icons-material/ExpandMore";
import HelpIcon from "@mui/icons-material/Help";
import LaptopIcon from "@mui/icons-material/Laptop";
import LocalFireDepartmentIcon from "@mui/icons-material/LocalFireDepartment";
import OpenInNewIcon from "@mui/icons-material/OpenInNew";
import PowerIcon from "@mui/icons-material/Power";
import PublicIcon from "@mui/icons-material/Public";
import SettingsIcon from "@mui/icons-material/Settings";
import StorageIcon from "@mui/icons-material/Storage";
import Collapse from "@mui/material/Collapse";
import List from "@mui/material/List";
import ListItemButton from "@mui/material/ListItemButton";
import ListItemIcon from "@mui/material/ListItemIcon";
import ListItemText from "@mui/material/ListItemText";
import { useState, type MouseEvent, type ReactNode } from "react";
import { destination, navigate } from "../navigation";
import type { Pages } from "../pages";
import { isSection } from "./menu";
import type { MenuEntry, ShellFacts } from "./types";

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
};

interface Props {
  entries: MenuEntry[];
  trail: MenuEntry[];
  shell: ShellFacts;
  pages: Pages;
}

export function Menu({ entries, ...rest }: Props) {
  return (
    <nav aria-label="Menu">
      <List dense disablePadding>
        {entries.map((entry) => (
          <Item key={entry.Id} entry={entry} depth={0} {...rest} />
        ))}
      </List>
    </nav>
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
  const icon =
    depth === 0 && ICONS[entry.CssClass] ? (
      <ListItemIcon sx={{ minWidth: 36 }}>{ICONS[entry.CssClass]}</ListItemIcon>
    ) : null;
  if (isSection(entry, depth)) {
    const open = toggled ?? trail.includes(entry);
    return (
      <>
        <ListItemButton
          sx={indent}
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
  const target = destination(entry.Url, shell, pages);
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
      sx={indent}
      selected={trail.at(-1) === entry}
      data-menu-url={entry.Url}
      {...((target.kind === "php" || target.kind === "external") && {
        target: "_blank",
        rel: "noopener noreferrer",
      })}
      onClick={(event: MouseEvent) => {
        if (target.kind !== "page") return;
        event.preventDefault();
        navigate(target.path, target.tab);
      }}
    >
      {icon}
      <ListItemText primary={entry.VisibleName} />
      {(target.kind === "php" || target.kind === "external") && (
        <OpenInNewIcon fontSize="small" sx={{ opacity: 0.6 }} />
      )}
    </ListItemButton>
  );
}
