// One form field, as layout_partials/form_input_tr.volt draws each type. Selects are native,
// so their options and selection are in the page as the stock page has them.
import InfoOutlinedIcon from "@mui/icons-material/InfoOutlined";
import SettingsIcon from "@mui/icons-material/Settings";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import FormControl from "@mui/material/FormControl";
import FormControlLabel from "@mui/material/FormControlLabel";
import FormHelperText from "@mui/material/FormHelperText";
import IconButton from "@mui/material/IconButton";
import InputLabel from "@mui/material/InputLabel";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import { useState, type ChangeEvent, type ReactNode } from "react";
import { useTranslations } from "../i18n";
import { Markup } from "./markup";
import {
  isSet,
  type FieldDefinition,
  type FieldValue,
  type Option,
} from "./types";

interface Props {
  field: FieldDefinition;
  value: FieldValue;
  options?: Option[];
  placeholder?: string;
  error?: string | string[];
  showHelp: boolean;
  onChange: (value: FieldValue) => void;
}

const text = (value: FieldValue) => (typeof value === "string" ? value : "");

/** A select's options, in their optgroups when they have them. */
function choices(options: Option[]): ReactNode {
  const groups = new Map<string, Option[]>();
  for (const option of options) {
    groups.set(option.optgroup, [
      ...(groups.get(option.optgroup) ?? []),
      option,
    ]);
  }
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

export function Field({
  field,
  value,
  options = [],
  placeholder,
  error,
  showHelp,
  onChange,
}: Props) {
  const t = useTranslations();
  const [ownHelp, setOwnHelp] = useState(false);
  const [added, setAdded] = useState("");
  if (field.type === "hidden" || field.type === "ignore") return null;
  const label = field.label ?? "";
  const readOnly = isSet(field.readonly);
  const hint = typeof field.hint === "string" ? field.hint : undefined;
  const help =
    typeof field.help === "string" && field.help !== "" ? field.help : null;
  const messages =
    error === undefined ? [] : Array.isArray(error) ? error : [error];
  const styles = typeof field.style === "string" ? field.style.split(" ") : [];
  const below = (
    <>
      {help && (showHelp || ownHelp) && (
        <FormHelperText component="div">
          <Markup html={help} />
        </FormHelperText>
      )}
      <FormHelperText error id={`help_block_${field.id}`} component="div">
        {Array.isArray(error)
          ? error.map((message) => <div key={message}>{message}</div>)
          : error}
      </FormHelperText>
    </>
  );
  const helpToggle = help && (
    <IconButton
      size="small"
      aria-label={t("help")}
      aria-pressed={ownHelp}
      onClick={() => setOwnHelp(!ownHelp)}
    >
      <InfoOutlinedIcon fontSize="small" />
    </IconButton>
  );
  const common = {
    id: field.id,
    label,
    fullWidth: true,
    size: "small" as const,
    error: messages.length > 0,
    slotProps: {
      htmlInput: { readOnly },
      inputLabel: { shrink: true },
    },
  };
  let control: ReactNode;
  switch (field.type) {
    case "checkbox":
      control = (
        <FormControlLabel
          label={label}
          control={
            <Checkbox
              id={field.id}
              checked={value === true}
              disabled={readOnly}
              onChange={(event) => onChange(event.target.checked)}
            />
          }
        />
      );
      break;
    case "dropdown":
    case "select_multiple": {
      const multiple = field.type === "select_multiple";
      const selected = Array.isArray(value) ? value : [];
      const pick = (event: ChangeEvent<HTMLSelectElement>) =>
        onChange(
          [...event.target.selectedOptions].map((option) => option.value),
        );
      const free =
        multiple && styles.includes("tokenize") && isSet(field.allownew);
      control = (
        <>
          <FormControl fullWidth size="small" error={messages.length > 0}>
            <InputLabel shrink htmlFor={field.id}>
              {label}
            </InputLabel>
            <NativeSelect
              value={multiple ? selected : (selected[0] ?? "")}
              onChange={pick}
              input={<OutlinedInput label={label} notched />}
              inputProps={{ id: field.id, multiple, disabled: readOnly }}
            >
              {choices(options)}
            </NativeSelect>
            {selected.length === 0 && (
              // 26.7.10's data-none-selected-text: the field's hint, else "Nothing selected".
              <FormHelperText>
                {isSet(field.hint) ? String(field.hint) : t("Nothing selected")}
              </FormHelperText>
            )}
          </FormControl>
          {free && (
            <Stack direction="row" spacing={1} sx={{ mt: 1 }}>
              <TextField
                size="small"
                label={t("Add")}
                value={added}
                onChange={(event) => setAdded(event.target.value)}
              />
              <Button
                disabled={added.trim() === ""}
                onClick={() => {
                  onChange([...selected, added.trim()]);
                  setAdded("");
                }}
              >
                {t("Add")}
              </Button>
            </Stack>
          )}
        </>
      );
      break;
    }
    case "info_link":
      // A link to the value, opened apart (26.7.10).
      control = (
        <Box>
          <Typography variant="caption" component="div" color="text.secondary">
            {label}
          </Typography>
          <Typography component="div" id={field.id}>
            {text(value) !== "" && (
              <a href={text(value)} target="_blank" rel="noreferrer noopener">
                {text(value)}
              </a>
            )}
          </Typography>
        </Box>
      );
      break;
    case "info":
      control = (
        <Box>
          <Typography variant="caption" component="div" color="text.secondary">
            {label}
          </Typography>
          <Typography component="div" id={field.id}>
            <Markup html={text(value)} />
          </Typography>
        </Box>
      );
      break;
    case "text":
    case "password":
    case "textbox":
    case "datetime":
    case "color":
      control = (
        <TextField
          {...common}
          type={
            field.type === "datetime"
              ? "datetime-local"
              : field.type === "textbox"
                ? undefined
                : field.type
          }
          autoComplete={field.type === "password" ? "new-password" : undefined}
          multiline={field.type === "textbox"}
          minRows={
            field.type === "textbox" ? Number(field.height ?? 5) : undefined
          }
          placeholder={placeholder ?? hint}
          value={text(value)}
          onChange={(event) => onChange(event.target.value)}
        />
      );
      break;
    default:
      control = (
        <TextField
          {...common}
          value={typeof value === "string" ? value : JSON.stringify(value)}
          slotProps={{ ...common.slotProps, htmlInput: { readOnly: true } }}
          helperText={`${t("Unsupported field type")}: ${field.type}`}
        />
      );
  }
  return (
    <Box data-field={field.id}>
      <Stack direction="row" spacing={1} sx={{ alignItems: "flex-start" }}>
        <Box sx={{ flexGrow: 1, minWidth: 0 }}>{control}</Box>
        {isSet(field.advanced) && (
          // form_input_tr.volt's cog beside an advanced field (26.7.10).
          <SettingsIcon
            data-advanced-mark
            aria-hidden
            fontSize="small"
            color="warning"
            sx={{ mt: 1 }}
          />
        )}
        {helpToggle}
      </Stack>
      {below}
    </Box>
  );
}
