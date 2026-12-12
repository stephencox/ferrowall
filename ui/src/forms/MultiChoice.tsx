// A multi-select as stock draws one (form_input_tr.volt). A selectpicker (bootstrap-select,
// `selectedTextFormat: values`) is a button reading the chosen labels joined ", ", or the
// placeholder; a `tokenize` field (tokenize2) shows a token per value, each with its remove,
// and no button. Either opens a checkbox per option under its optgroup, with the
// selectpicker's live search (`data-live-search`), "Select All" and "Clear All". The native select stays in the page, clipped to 1x1 as both plugins keep it,
// holding the options and selection.
import ArrowDropDownIcon from "@mui/icons-material/ArrowDropDown";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Chip from "@mui/material/Chip";
import FormControl from "@mui/material/FormControl";
import FormControlLabel from "@mui/material/FormControlLabel";
import InputLabel from "@mui/material/InputLabel";
import ListSubheader from "@mui/material/ListSubheader";
import OutlinedInput from "@mui/material/OutlinedInput";
import Popover from "@mui/material/Popover";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import {
  useId,
  useRef,
  useState,
  type HTMLAttributes,
  type KeyboardEvent,
  type ReactNode,
  type Ref,
} from "react";
import { useTranslations } from "../i18n";
import type { Option } from "./types";

/** A select's options, in their optgroups when they have them. */
export function choices(options: Option[]): ReactNode {
  const groups = grouped(options);
  const list = (items: Option[]) =>
    items.map((option) => (
      <option key={option.value} value={option.value}>
        {option.label}
      </option>
    ));
  if (groups.size === 1 && groups.has("")) return list(options);
  return [...groups].map(([group, items]) =>
    group === "" ? (
      list(items)
    ) : (
      <optgroup key={group} label={group}>
        {list(items)}
      </optgroup>
    ),
  );
}

function grouped(options: Option[]): Map<string, Option[]> {
  const groups = new Map<string, Option[]>();
  for (const option of options) {
    groups.set(option.optgroup, [
      ...(groups.get(option.optgroup) ?? []),
      option,
    ]);
  }
  return groups;
}

/** What the closed control takes from what the outlined input passes its input. */
type ControlProps<E> = Pick<
  HTMLAttributes<HTMLElement>,
  | "id"
  | "className"
  | "children"
  | "onFocus"
  | "onBlur"
  | "onKeyDown"
  | "aria-invalid"
  | "aria-describedby"
  | "aria-labelledby"
  | "aria-haspopup"
  | "aria-expanded"
> & { ref?: Ref<E>; disabled?: boolean };

/** The selectpicker's button, in the outlined input's place so it has that field's size,
 * border and focus ring. */
function Summary({
  ref,
  id,
  className,
  disabled,
  children,
  onFocus,
  onBlur,
  "aria-invalid": invalid,
  "aria-describedby": describedBy,
  "aria-labelledby": labelledBy,
  "aria-haspopup": popup,
  "aria-expanded": expanded,
}: ControlProps<HTMLButtonElement>) {
  return (
    <button
      ref={ref}
      type="button"
      id={id}
      className={className}
      disabled={disabled}
      onFocus={onFocus}
      onBlur={onBlur}
      aria-invalid={invalid}
      aria-describedby={describedBy}
      aria-labelledby={labelledBy}
      aria-haspopup={popup}
      aria-expanded={expanded}
    >
      {children}
    </button>
  );
}

/** tokenize2's token list, in the outlined input's place: a combobox holding the tokens, so
 * the page has no button stock doesn't. */
function Tokens({
  ref,
  id,
  className,
  disabled,
  children,
  onFocus,
  onBlur,
  onKeyDown,
  "aria-invalid": invalid,
  "aria-describedby": describedBy,
  "aria-labelledby": labelledBy,
  "aria-haspopup": popup,
  "aria-expanded": expanded,
}: ControlProps<HTMLDivElement>) {
  return (
    <div
      ref={ref}
      role="combobox"
      tabIndex={disabled ? -1 : 0}
      id={id}
      className={className}
      onFocus={onFocus}
      onBlur={onBlur}
      onKeyDown={onKeyDown}
      aria-disabled={disabled}
      aria-invalid={invalid}
      aria-describedby={describedBy}
      aria-labelledby={labelledBy}
      aria-haspopup={popup}
      aria-expanded={expanded}
    >
      {children}
    </div>
  );
}

/** Visually hidden but laid out, so the select still has client rects. */
const clipped = {
  position: "absolute",
  width: 1,
  height: 1,
  overflow: "hidden",
  clip: "rect(0 0 0 0)",
  whiteSpace: "nowrap",
} as const;

export function MultiChoice({
  id,
  label,
  options,
  value,
  placeholder,
  disabled,
  error,
  tokenize,
  onChange,
}: {
  id: string;
  label: string;
  options: Option[];
  value: string[];
  placeholder: string;
  disabled?: boolean;
  error?: boolean;
  /** Drawn as tokenize2 draws a `tokenize` field, rather than as a selectpicker. */
  tokenize?: boolean;
  onChange: (value: string[]) => void;
}) {
  const t = useTranslations();
  const labelId = useId();
  const controlId = useId();
  const control = useRef<HTMLDivElement>(null);
  const shown = useRef<HTMLElement>(null);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const [search, setSearch] = useState("");
  // Values that are no option (a tokenize field's typed entries) stay, listed after the
  // options, as stock's tokenizer adds an option to the select for each typed value.
  const known = new Set(options.map((option) => option.value));
  const free = value
    .filter((item) => !known.has(item))
    .map((item) => ({ value: item, label: item, optgroup: "" }));
  const all = [...options, ...free];
  const chosen = new Set(value);
  const picked = all.filter((option) => chosen.has(option.value));
  const change = (next: Set<string>) =>
    onChange(
      all.map((option) => option.value).filter((item) => next.has(item)),
    );
  const open = () => {
    if (disabled) return;
    setSearch("");
    setAnchor(control.current);
  };
  // bootstrap-select's live search: the options whose label or value holds the phrase.
  const phrase = search.trim().toLowerCase();
  const listed = all.filter(
    (option) =>
      option.label.toLowerCase().includes(phrase) ||
      option.value.toLowerCase().includes(phrase),
  );
  const toggle = (item: string) => {
    const next = new Set(chosen);
    if (!next.delete(item)) next.add(item);
    change(next);
  };
  const empty = (
    <Box component="span" sx={{ color: "text.secondary" }}>
      {placeholder}
    </Box>
  );
  const reading = tokenize
    ? picked.map((option) => (
        <Chip
          key={option.value}
          size="small"
          label={option.label}
          onDelete={disabled ? undefined : () => toggle(option.value)}
        />
      ))
    : picked.map((option) => option.label).join(", ");
  const row = (option: Option) => (
    <FormControlLabel
      key={option.value}
      sx={{ mx: 0, pr: 2 }}
      label={option.label}
      control={
        <Checkbox
          size="small"
          checked={chosen.has(option.value)}
          onChange={() => toggle(option.value)}
        />
      }
    />
  );
  const groups = grouped(listed);
  return (
    <>
      <FormControl
        ref={control}
        fullWidth
        size="small"
        error={error}
        disabled={disabled}
      >
        <InputLabel shrink id={labelId}>
          {label}
        </InputLabel>
        <OutlinedInput
          label={label}
          notched
          inputRef={shown}
          inputComponent={tokenize ? Tokens : Summary}
          inputProps={{
            id: controlId,
            // The button is named by its label and what it reads; the token list by its label.
            "aria-labelledby": tokenize ? labelId : `${labelId} ${controlId}`,
            // The list opens as a dialog: a group of checkboxes with its own buttons,
            // which a listbox, holding only options, can't be.
            "aria-haspopup": "dialog",
            "aria-expanded": anchor !== null,
            // A button opens on Enter and Space itself; the token list is told to.
            onKeyDown: (event: KeyboardEvent<HTMLElement>) => {
              if (
                tokenize &&
                event.target === event.currentTarget &&
                (event.key === "Enter" || event.key === " ")
              ) {
                event.preventDefault();
                open();
              }
            },
            children: picked.length === 0 ? empty : reading,
          }}
          onClick={open}
          endAdornment={
            <ArrowDropDownIcon
              sx={{ pointerEvents: "none", color: "action.active" }}
            />
          }
          sx={{
            cursor: disabled ? "default" : "pointer",
            "& .MuiOutlinedInput-input": tokenize
              ? {
                  cursor: "inherit",
                  height: "auto",
                  minHeight: "1.4375em",
                  display: "flex",
                  flexWrap: "wrap",
                  alignItems: "center",
                  gap: 0.5,
                  py: "6px",
                }
              : {
                  cursor: "inherit",
                  textAlign: "left",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                },
          }}
        />
        <select
          multiple
          id={id}
          tabIndex={-1}
          aria-hidden
          disabled={disabled}
          value={value}
          // A mirror of the dropdown: the list changes the value, never this select.
          onChange={() => undefined}
          onFocus={() => shown.current?.focus()}
          style={clipped}
        >
          {choices(all)}
        </select>
      </FormControl>
      {/* Outside the FormControl, whose error and focus would pass to every option. */}
      <Popover
        open={anchor !== null}
        anchorEl={anchor}
        onClose={() => setAnchor(null)}
        anchorOrigin={{ vertical: "bottom", horizontal: "left" }}
        slotProps={{
          paper: {
            role: "dialog",
            "aria-labelledby": labelId,
            sx: { minWidth: anchor?.offsetWidth, maxHeight: 400 },
          },
        }}
      >
        <Box
          role="group"
          aria-labelledby={labelId}
          sx={{ display: "flex", flexDirection: "column", pb: 1 }}
        >
          <TextField
            type="search"
            size="small"
            autoFocus
            placeholder={t("Search")}
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            slotProps={{ htmlInput: { "aria-label": t("Search") } }}
            sx={{ mx: 1, mt: 1 }}
          />
          <Stack direction="row" spacing={1} sx={{ px: 1, py: 0.5 }}>
            {/* As bootstrap-select's: the options shown, added to those picked. */}
            <Button
              size="small"
              onClick={() =>
                change(
                  new Set([...chosen, ...listed.map((option) => option.value)]),
                )
              }
            >
              {t("Select All")}
            </Button>
            <Button size="small" onClick={() => change(new Set())}>
              {t("Clear All")}
            </Button>
          </Stack>
          {[...groups].map(([group, items]) =>
            group === "" ? (
              items.map(row)
            ) : (
              <Box
                key={group}
                sx={{ display: "flex", flexDirection: "column" }}
              >
                <ListSubheader component="div" disableSticky>
                  {group}
                </ListSubheader>
                {items.map(row)}
              </Box>
            ),
          )}
        </Box>
      </Popover>
    </>
  );
}
