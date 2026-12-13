// What the sections of www/interfaces.php share: the page's `$pconfig` as the form holds it
// (a text, a ticked box, nothing), and a section's rows drawn as the stock form's: a table
// with its heading, a title cell and the control.
import Box from "@mui/material/Box";
import Checkbox from "@mui/material/Checkbox";
import FormControl from "@mui/material/FormControl";
import FormControlLabel from "@mui/material/FormControlLabel";
import FormHelperText from "@mui/material/FormHelperText";
import InputLabel from "@mui/material/InputLabel";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Paper from "@mui/material/Paper";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import { useEffect, useId, type ChangeEvent, type ReactNode } from "react";
import { useTranslations } from "../../i18n";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_HEAD,
  STACKED_ROW,
  STACKED_TABLE,
  STICKY_SAVE,
  WRAP_HELP,
  stackedLabel,
} from "../../table/stack";

export type Form = Record<string, unknown>;

/** What each section of the page is given: the form, and how to change a field. */
export interface InterfaceSection {
  form: Form;
  onChange: (key: string, value: unknown) => void;
  errors?: string[];
}

export const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

/** A box the form shows ticked: `true`, or a setting that isn't empty. */
export const ticked = (value: unknown) =>
  value === true || (text(value) !== "" && text(value) !== "0");

export function Section({
  title,
  children,
  aside,
}: {
  title: string;
  children: ReactNode;
  /** What the heading's row shows on its right (a page's "full help"). */
  aside?: ReactNode;
}) {
  return (
    <Paper variant="outlined">
      <Table size="small" sx={STACKED_TABLE}>
        <TableHead sx={STACKED_HEAD}>
          <TableRow sx={STACKED_ROW}>
            <TableCell sx={STACKED_CELL} colSpan={aside ? 1 : 2}>
              <strong>{title}</strong>
            </TableCell>
            {aside && (
              <TableCell align="right" sx={STACKED_CELL}>
                {aside}
              </TableCell>
            )}
          </TableRow>
        </TableHead>
        <TableBody sx={STACKED_BODY}>{children}</TableBody>
      </Table>
    </Paper>
  );
}

export function Row({
  title,
  children,
  sticky,
}: {
  title: string;
  children: ReactNode;
  /** The form's Save row, kept in reach on a phone. */
  sticky?: boolean;
}) {
  return (
    <TableRow sx={sticky ? { ...STACKED_ROW, ...STICKY_SAVE } : STACKED_ROW}>
      <TableCell
        sx={{
          ...stackedLabel("22%"),
          // An empty title has no block of its own below `md`, as `legacy_page`'s SaveRow.
          ...(title === "" && {
            display: { xs: "none", md: "table-cell" },
          }),
        }}
      >
        {title}
      </TableCell>
      <TableCell sx={STACKED_CELL}>{children}</TableCell>
    </TableRow>
  );
}

export function TextRow({
  form,
  onChange,
  name,
  label,
  help,
  type = "text",
}: InterfaceSection & {
  name: string;
  label: string;
  help?: string;
  type?: string;
}) {
  return (
    <Row title={label}>
      <TextField
        size="small"
        type={type}
        label={label}
        value={text(form[name])}
        onChange={(event) => onChange(name, event.target.value)}
        helperText={help}
        slotProps={{ formHelperText: { sx: WRAP_HELP } }}
      />
    </Row>
  );
}

export function CheckRow({
  form,
  onChange,
  name,
  title,
  label,
  help,
}: InterfaceSection & {
  name: string;
  title: string;
  label: string;
  help?: string;
}) {
  return (
    <Row title={title}>
      <FormControlLabel
        control={
          <Checkbox
            checked={ticked(form[name])}
            onChange={(event) => onChange(name, event.target.checked)}
            // A box with no label of its own is named by its row's title.
            slotProps={{ input: { "aria-label": label || title } }}
          />
        }
        label={label}
      />
      {help && <Box sx={WRAP_HELP}>{help}</Box>}
    </Row>
  );
}

export function Select({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: string;
  options: [string, string][];
  onChange: (value: string) => void;
}) {
  const t = useTranslations();
  const id = useId();
  // A browser's select shows, and posts, its first option when its value is none of them
  // (a setting the stock page doesn't store, such as an outbound rule's "any" protocol).
  const first = options[0]?.[0];
  const held = options.some(([option]) => option === value);
  useEffect(() => {
    if (!held && first !== undefined) onChange(first);
  }, [held, first, onChange]);
  return (
    <FormControl size="small" sx={{ minWidth: 160 }}>
      <InputLabel shrink htmlFor={id}>
        {label}
      </InputLabel>
      <NativeSelect
        value={value}
        onChange={(event: ChangeEvent<HTMLSelectElement>) =>
          onChange(event.target.value)
        }
        input={<OutlinedInput label={label} notched />}
        inputProps={{ id }}
      >
        {options.map(([option, caption]) => (
          <option key={option} value={option}>
            {caption}
          </option>
        ))}
      </NativeSelect>
      {options.length === 0 && (
        // The stock selectpicker's noneSelectedText, for a select with nothing to offer.
        <FormHelperText>{t("Nothing selected")}</FormHelperText>
      )}
    </FormControl>
  );
}

/** A select of prefix lengths, `from` down to 1, as the page draws them. */
export function bits(from: number): [string, string][] {
  return Array.from({ length: from }, (_, i) => {
    const value = String(from - i);
    return [value, value];
  });
}

/**
 * The form as a browser posts it: each text (an unset one as the empty text the field
 * shows), each ticked box as the page's `yes`, unticked ones left out.
 */
export function posted(form: Form): Record<string, string> {
  const body: Record<string, string> = {};
  for (const [key, value] of Object.entries(form)) {
    if (value === true) body[key] = "yes";
    else if (typeof value === "string" || typeof value === "number")
      body[key] = String(value);
  }
  return body;
}
