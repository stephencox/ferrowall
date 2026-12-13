// A grid's rows as cards, for a phone: ModelGrid works out what each card shows and does,
// and this draws it. Stock has no phone layout; its grid scrolls sideways.
import MoreVertIcon from "@mui/icons-material/MoreVert";
import Box from "@mui/material/Box";
import Checkbox from "@mui/material/Checkbox";
import IconButton from "@mui/material/IconButton";
import ListSubheader from "@mui/material/ListSubheader";
import Menu from "@mui/material/Menu";
import MenuItem from "@mui/material/MenuItem";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import { Fragment, useState, type MouseEvent, type ReactNode } from "react";
import { useTranslations } from "../i18n";
import { MONO } from "../theme";

export interface CardCommand {
  /** The command's kind (edit, copy, delete), whatever its label: the parity tool's handle. */
  command?: string;
  label: string;
  run: () => void;
  /** Shown but not offered: a delete while the rows are kept ones. */
  disabled?: boolean;
}

/** A bucket row, drawn as a subheader between the cards, or a row's card. */
export type CardItem =
  | { kind: "group"; key: string; content: ReactNode }
  | {
      kind: "card";
      key: string;
      /** A child row, drawn indented under its parent. */
      child: boolean;
      /** The tree column's expand control. */
      lead?: ReactNode;
      title: ReactNode;
      status?: ReactNode;
      /** The other columns' cells by column id, drawn on one line. */
      rest: { key: string; node: ReactNode }[];
      /** The page's own commands for the row. */
      extra?: ReactNode;
      commands: CardCommand[];
      /** What a tap on the card does: open its editor. */
      open?: () => void;
      select?: { checked: boolean; disabled?: boolean; onChange: () => void };
    };

/** Long addresses and descriptions wrap anywhere rather than widen the card. */
const WRAP = { minWidth: 0, overflowWrap: "anywhere" } as const;

/** A tap on these is theirs, not the card's. */
const CONTROLS = "a, button, input, label, [data-rowtoggle]";

export function GridCards({ items }: { items: CardItem[] }) {
  return (
    // Gaps rather than margins: Stack's margin reset on its children would undo a child
    // card's indent.
    <Stack spacing={1} useFlexGap>
      {items.map((item) =>
        item.kind === "card" ? (
          <Card key={item.key} item={item} />
        ) : (
          // `data-card-group` tells the parity tool's phone check that a collapsed group's
          // rows are behind its header, not missing their cards.
          <ListSubheader
            key={item.key}
            component="div"
            disableSticky
            data-card-group=""
          >
            {item.content}
          </ListSubheader>
        ),
      )}
    </Stack>
  );
}

function Card({ item }: { item: Extract<CardItem, { kind: "card" }> }) {
  const t = useTranslations();
  const { open } = item;
  const tap = (event: MouseEvent<HTMLElement>) => {
    const target = event.target as Element;
    // The Actions menu is in a portal, outside the card, though its clicks bubble here.
    if (!open || !event.currentTarget.contains(target)) return;
    const control = target.closest(CONTROLS);
    if (control && event.currentTarget.contains(control)) return;
    open();
  };
  const rest = item.rest.filter(
    ({ node }) => node !== "" && node !== null && node !== undefined,
  );
  return (
    <Paper
      variant="outlined"
      data-card=""
      onClick={tap}
      sx={{
        display: "flex",
        alignItems: "flex-start",
        gap: 1,
        minWidth: 0,
        p: 1,
        ml: item.child ? 3 : 0,
        cursor: open ? "pointer" : undefined,
      }}
    >
      {item.select && (
        <Checkbox
          size="small"
          checked={item.select.checked}
          disabled={item.select.disabled}
          onChange={item.select.onChange}
          slotProps={{ input: { "aria-label": t("Select") } }}
        />
      )}
      <Box sx={{ flexGrow: 1, minWidth: 0 }}>
        <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
          {item.lead}
          <Box sx={{ ...WRAP, flexGrow: 1, fontWeight: 500 }}>{item.title}</Box>
          {item.status}
        </Stack>
        {rest.length > 0 && (
          <Box
            sx={{
              ...WRAP,
              fontFamily: MONO,
              fontSize: "0.875rem",
              color: "text.secondary",
            }}
          >
            {rest.map(({ key, node }, index) => (
              <Fragment key={key}>
                {index > 0 && " · "}
                {node}
              </Fragment>
            ))}
          </Box>
        )}
        {item.extra}
      </Box>
      {item.commands.length > 0 && <Actions commands={item.commands} />}
    </Paper>
  );
}

/** The card's commands behind one button, as the desktop's icons are. */
function Actions({ commands }: { commands: CardCommand[] }) {
  const t = useTranslations();
  const [anchor, setAnchor] = useState<HTMLElement>();
  return (
    <>
      <IconButton
        aria-label={t("Actions")}
        aria-haspopup="menu"
        onClick={(event) => setAnchor(event.currentTarget)}
      >
        <MoreVertIcon />
      </IconButton>
      <Menu
        anchorEl={anchor}
        open={anchor !== undefined}
        onClose={() => setAnchor(undefined)}
      >
        {commands.map((command) => (
          <MenuItem
            key={command.label}
            data-command={command.command}
            disabled={command.disabled}
            onClick={() => {
              setAnchor(undefined);
              command.run();
            }}
          >
            {command.label}
          </MenuItem>
        ))}
      </Menu>
    </>
  );
}
