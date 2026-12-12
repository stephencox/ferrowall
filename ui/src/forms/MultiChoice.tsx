// A multi-select as stock's selectpicker (bootstrap-select, `selectedTextFormat: values`)
// draws one: closed, the chosen labels joined ", ", or the placeholder; open, a checkbox per
// option under its optgroup, with "Select All" and "Clear". The native select stays in the
// page, clipped to 1x1 as bootstrap-select keeps its own, holding the options and selection.
import ArrowDropDownIcon from "@mui/icons-material/ArrowDropDown";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import FormControl from "@mui/material/FormControl";
import FormControlLabel from "@mui/material/FormControlLabel";
import InputLabel from "@mui/material/InputLabel";
import ListSubheader from "@mui/material/ListSubheader";
import OutlinedInput from "@mui/material/OutlinedInput";
import Popover from "@mui/material/Popover";
import Stack from "@mui/material/Stack";
import {
  useId,
  useRef,
  useState,
  type HTMLAttributes,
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

/** The closed control, in the outlined input's place so it has that field's size, border and
 * focus ring. Only a button's attributes are taken from what the input passes. */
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
}: Pick<
  HTMLAttributes<HTMLElement>,
  | "id"
  | "className"
  | "children"
  | "onFocus"
  | "onBlur"
  | "aria-invalid"
  | "aria-describedby"
  | "aria-labelledby"
  | "aria-haspopup"
  | "aria-expanded"
> & { ref?: Ref<HTMLButtonElement>; disabled?: boolean }) {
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
  onChange,
}: {
  id: string;
  label: string;
  options: Option[];
  value: string[];
  placeholder: string;
  disabled?: boolean;
  error?: boolean;
  onChange: (value: string[]) => void;
}) {
  const t = useTranslations();
  const labelId = useId();
  const buttonId = useId();
  const control = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  // Values that are no option (a tokenize field's typed entries) stay, listed after the
  // options, as stock's tokenizer adds an option to the select for each typed value.
  const known = new Set(options.map((option) => option.value));
  const free = value
    .filter((item) => !known.has(item))
    .map((item) => ({ value: item, label: item, optgroup: "" }));
  const all = [...options, ...free];
  const chosen = new Set(value);
  const summary = all
    .filter((option) => chosen.has(option.value))
    .map((option) => option.label)
    .join(", ");
  const change = (next: Set<string>) =>
    onChange(
      all.map((option) => option.value).filter((item) => next.has(item)),
    );
  const toggle = (item: string) => {
    const next = new Set(chosen);
    if (!next.delete(item)) next.add(item);
    change(next);
  };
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
  const groups = grouped(all);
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
          inputRef={button}
          inputComponent={Summary}
          inputProps={{
            id: buttonId,
            "aria-labelledby": `${labelId} ${buttonId}`,
            "aria-haspopup": "listbox",
            "aria-expanded": anchor !== null,
            children: summary || (
              <Box component="span" sx={{ color: "text.secondary" }}>
                {placeholder}
              </Box>
            ),
          }}
          onClick={() => {
            if (!disabled) setAnchor(control.current);
          }}
          endAdornment={
            <ArrowDropDownIcon
              sx={{ pointerEvents: "none", color: "action.active" }}
            />
          }
          sx={{
            cursor: disabled ? "default" : "pointer",
            "& .MuiOutlinedInput-input": {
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
          onFocus={() => button.current?.focus()}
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
          paper: { sx: { minWidth: anchor?.offsetWidth, maxHeight: 400 } },
        }}
      >
        <Box
          role="listbox"
          aria-multiselectable="true"
          aria-labelledby={labelId}
          sx={{ display: "flex", flexDirection: "column", pb: 1 }}
        >
          <Stack direction="row" spacing={1} sx={{ px: 1, py: 0.5 }}>
            <Button
              size="small"
              onClick={() => change(new Set(all.map((option) => option.value)))}
            >
              {t("Select All")}
            </Button>
            <Button size="small" onClick={() => change(new Set())}>
              {t("Clear")}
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
