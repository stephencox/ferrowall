// A form's fields, as layout_partials/base_form.volt lays them out: its sections, its tabs,
// and the "advanced mode" and "full help" switches when any field has either. Used by the
// settings form and by a grid's edit dialog.
import ExpandLessIcon from "@mui/icons-material/ExpandLess";
import ExpandMoreIcon from "@mui/icons-material/ExpandMore";
import Box from "@mui/material/Box";
import ButtonBase from "@mui/material/ButtonBase";
import Checkbox from "@mui/material/Checkbox";
import Collapse from "@mui/material/Collapse";
import FormControlLabel from "@mui/material/FormControlLabel";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import Typography from "@mui/material/Typography";
import { Fragment, useState, type ReactNode } from "react";
import { useTranslations } from "../i18n";
import { Field } from "./Field";
import { Markup } from "./markup";
import { fieldsOf, type ModelData } from "./model";
import {
  isSet,
  type FieldDefinition,
  type FieldValue,
  type FormDefinition,
  type Section,
} from "./types";

export type Messages = Record<string, string | string[]>;

/** A page's own rule for which fields show, given the values (a page's change handlers). */
/** A page's rule for what shows: each field, and each section by its header (whose
 * `style` the page's script toggles, as ca.volt's `.action` headers). */
export type Shown = (
  field: FieldDefinition | Section,
  values: Record<string, FieldValue>,
) => boolean;

/** The form's tabs as title and form, subtabs listed under their tab's title. */
export function tabsOf(form: FormDefinition): [string, FormDefinition][] {
  return (form.tabs ?? []).flatMap((tab): [string, FormDefinition][] =>
    tab.subtabs
      ? tab.subtabs.map((sub) => [`${tab.tab_descr}: ${sub.tab_descr}`, sub])
      : [[tab.tab_descr, tab]],
  );
}

/** What handleFormValidation() does with failed fields: the view that shows them. */
export interface View {
  advanced: boolean;
  help: boolean;
  tab: number;
}

/** `view` changed so every field in `messages` is shown: advanced fields, their tab. */
export function revealed(
  form: FormDefinition,
  view: View,
  messages: Messages,
): View {
  const failed = fieldsOf(form).filter((field) => field.id in messages);
  const next = { ...view };
  if (failed.some((field) => isSet(field.advanced))) next.advanced = true;
  const first = failed[0];
  if (first) {
    const at = tabsOf(form).findIndex(([, sub]) =>
      fieldsOf(sub).some((field) => field.id === first.id),
    );
    if (at !== -1) next.tab = at;
  }
  return next;
}

/** A page's rule for whether a section is open (a page's script clicking its header, as
 * ca.volt's PEM section for an import); `undefined` leaves it to the form and the user. A
 * change of the answer starts the section over from it. */
export type Opened = (
  section: Section,
  values: Record<string, FieldValue>,
) => boolean | undefined;

/** A page's own markup for one field, in place of the standard input. */
export type FieldRenderer = (props: {
  field: FieldDefinition;
  value: FieldValue;
  model: ModelData;
  /** The field's validation messages, as the form shows them under a field. */
  error?: string | string[];
  onChange: (id: string, value: FieldValue) => void;
}) => ReactNode;

interface Props {
  form: FormDefinition;
  model: ModelData;
  errors: Messages;
  view: View;
  onView: (view: View) => void;
  onChange: (id: string, value: FieldValue) => void;
  shown?: Shown;
  opened?: Opened;
  renderers?: Record<string, FieldRenderer>;
  /** The page's own tabs after the form's (a volt's extra `<li>` in base_tabs_header), each
   * its title and content. */
  extraTabs?: [string, ReactNode][];
  /** A dialog's "Search form" phrase (26.7.10): only what matches it shows. */
  search?: string;
}

/** Text as initFormSearchUI() compares it: lower case, markup and entities read. */
function plain(text: string): string {
  return new DOMParser()
    .parseFromString(text, "text/html")
    .body.textContent.toLowerCase();
}

/** The text a field's row shows: its label, help and choices. */
function rowText(field: FieldDefinition, model: ModelData): string {
  const help = typeof field.help === "string" ? field.help : "";
  const choices = (model.options[field.id] ?? [])
    .map((option) => option.label)
    .join(" ");
  return plain(`${field.label ?? ""} ${help} ${choices}`);
}

/** initFormSearchUI()'s filter of one section: every field when its title matches, the
 * fields after a matching subheader, and any field whose own text matches, with the
 * subheader above it; advanced or not. `undefined` without a search. */
function searched(
  section: Section,
  terms: string[],
  model: ModelData,
): FieldDefinition[] | undefined {
  if (terms.length === 0) return undefined;
  const all = (text: string) => terms.every((term) => text.includes(term));
  const sectionMatches = all(plain(section.label ?? ""));
  const found: FieldDefinition[] = [];
  let subheader: FieldDefinition | undefined;
  let subheaderMatches = false;
  for (const field of section.children) {
    if (field.type === "subheader") {
      subheader = field;
      subheaderMatches = all(plain(field.label ?? ""));
      continue;
    }
    if (sectionMatches || subheaderMatches || all(rowText(field, model))) {
      if (subheader && !found.includes(subheader)) found.push(subheader);
      found.push(field);
    }
  }
  return found;
}

export function FormBody({
  form,
  model,
  errors,
  view,
  onView,
  onChange,
  shown: rule,
  opened: ruled,
  renderers,
  extraTabs = [],
  search = "",
}: Props) {
  const t = useTranslations();
  const fields = fieldsOf(form);
  const tabs = tabsOf(form);
  // Sections opened or closed on their header, by title and place.
  const [toggled, setToggled] = useState<Record<string, boolean>>({});
  // The page rule's answer for each section; when one changes, that section starts over
  // from it (the stock scripts click the header again on each change).
  const answers: Record<string, string> = {};
  [form.sections, ...tabsOf(form).map(([, sub]) => sub.sections)].forEach(
    (list, at) => {
      list.forEach((section, index) => {
        answers[`${at}:${section.label ?? ""}${index}`] = String(
          ruled?.(section, model.values),
        );
      });
    },
  );
  const [answered, setAnswered] = useState(answers);
  const changed = Object.keys(answers).filter(
    (key) => answered[key] !== answers[key],
  );
  if (changed.length > 0) {
    setAnswered(answers);
    setToggled((current) =>
      Object.fromEntries(
        Object.entries(current).filter(([key]) => !changed.includes(key)),
      ),
    );
  }
  const terms = search.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const sections = (list: Section[], at: number) =>
    list.map((section, index) => {
      const asked = ruled?.(section, model.values);
      const key = `${at}:${section.label ?? ""}${index}`;
      // base_form.volt marks only an advanced section's title row; its fields show by
      // their own `advanced`.
      if (rule && section.type && !rule(section, model.values)) return null;
      const matching = searched(section, terms, model);
      if (matching?.length === 0) return null;
      const titled =
        matching !== undefined || view.advanced || !isSet(section.advanced);
      const shown = (matching ?? section.children).filter(
        (field) =>
          (matching !== undefined || view.advanced || !isSet(field.advanced)) &&
          (!rule || rule(field, model.values)),
      );
      // base_form.volt: a header opens and closes its section unless `static`; `collapse`
      // starts it closed. One holding a failed field is shown, so the message is seen.
      const titledHeader = Boolean(titled && section.type && section.label);
      const fixed = !titledHeader || isSet(section.static);
      const failed = section.children.some((field) => field.id in errors);
      const open =
        fixed ||
        failed ||
        matching !== undefined ||
        (toggled[key] ?? asked ?? !isSet(section.collapse));
      return (
        <Stack key={key} spacing={2}>
          {titledHeader && (
            <Typography
              variant="subtitle1"
              component="h2"
              sx={{ fontWeight: 600 }}
            >
              {fixed ? (
                <Markup html={section.label ?? ""} />
              ) : (
                <ButtonBase
                  aria-expanded={open}
                  onClick={() =>
                    setToggled((current) => ({ ...current, [key]: !open }))
                  }
                  sx={{ font: "inherit", gap: 0.5 }}
                >
                  <Markup html={section.label ?? ""} />
                  {open ? (
                    <ExpandLessIcon fontSize="small" />
                  ) : (
                    <ExpandMoreIcon fontSize="small" />
                  )}
                </ButtonBase>
              )}
            </Typography>
          )}
          <Collapse in={open} unmountOnExit>
            <Stack spacing={2}>
              {shown.map((field) => {
                const own = renderers?.[field.id];
                if (own)
                  return (
                    <Fragment key={field.id}>
                      {own({
                        field,
                        value: model.values[field.id] ?? "",
                        model,
                        error: errors[field.id],
                        onChange,
                      })}
                    </Fragment>
                  );
                return (
                  <Field
                    key={field.id}
                    field={field}
                    value={model.values[field.id] ?? ""}
                    options={model.options[field.id]}
                    placeholder={model.placeholders[field.id]}
                    error={errors[field.id]}
                    showHelp={view.help}
                    onChange={(value) => onChange(field.id, value)}
                  />
                );
              })}
            </Stack>
          </Collapse>
        </Stack>
      );
    });
  const anyAdvanced = fields.some((field) => isSet(field.advanced));
  const anyHelp = fields.some((field) => isSet(field.help));
  const toggle = (
    label: string,
    checked: boolean,
    change: (on: boolean) => void,
  ) => (
    <FormControlLabel
      label={label}
      control={
        <Checkbox
          checked={checked}
          onChange={(event) => change(event.target.checked)}
        />
      }
    />
  );
  return (
    <Stack spacing={3}>
      {(anyAdvanced || anyHelp) && (
        <Stack direction="row" sx={{ justifyContent: "space-between" }}>
          <Box>
            {anyAdvanced &&
              toggle(t("advanced mode"), view.advanced, (advanced) =>
                onView({ ...view, advanced }),
              )}
          </Box>
          {anyHelp &&
            toggle(t("full help"), view.help, (help) =>
              onView({ ...view, help }),
            )}
        </Stack>
      )}
      {sections(form.sections, 0)}
      {terms.length > 0 &&
        [form.sections, ...tabs.map(([, sub]) => sub.sections)].every((list) =>
          list.every(
            (section) => searched(section, terms, model)?.length === 0,
          ),
        ) && (
          <Typography color="text.secondary" sx={{ textAlign: "center" }}>
            {t("No matches found")}
          </Typography>
        )}
      {tabs.length > 0 && (
        <>
          <Tabs
            value={view.tab}
            onChange={(_, tab: number) => onView({ ...view, tab })}
          >
            {tabs.map(([title]) => (
              <Tab key={title} label={title} />
            ))}
            {extraTabs.map(([title]) => (
              <Tab key={title} label={title} />
            ))}
          </Tabs>
          {tabs.map(([title, sub], index) => (
            <Box key={title} hidden={index !== view.tab} role="tabpanel">
              <Stack spacing={3}>{sections(sub.sections, index + 1)}</Stack>
            </Box>
          ))}
          {extraTabs.map(([title, content], index) => (
            <Box
              key={title}
              hidden={tabs.length + index !== view.tab}
              role="tabpanel"
            >
              {content}
            </Box>
          ))}
        </>
      )}
    </Stack>
  );
}
