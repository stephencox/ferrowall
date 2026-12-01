// A form's fields, as layout_partials/base_form.volt lays them out: its sections, its tabs,
// and the "advanced mode" and "full help" switches when any field has either. Used by the
// settings form and by a grid's edit dialog.
import Box from "@mui/material/Box";
import Checkbox from "@mui/material/Checkbox";
import FormControlLabel from "@mui/material/FormControlLabel";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import Typography from "@mui/material/Typography";
import { Fragment, type ReactNode } from "react";
import { useTranslations } from "../i18n";
import { Field } from "./Field";
import { Markup } from "./markup";
import { fieldsOf, subtabs, type ModelData } from "./model";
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
    Array.isArray(tab)
      ? [[tab[1], tab[2]]]
      : subtabs(tab.subtabs).map(([, title, sub]) => [
          `${tab[1]}: ${title}`,
          sub,
        ]),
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
  renderers?: Record<string, FieldRenderer>;
  /** The page's own tabs after the form's (a volt's extra `<li>` in base_tabs_header), each
   * its title and content. */
  extraTabs?: [string, ReactNode][];
}

export function FormBody({
  form,
  model,
  errors,
  view,
  onView,
  onChange,
  shown: rule,
  renderers,
  extraTabs = [],
}: Props) {
  const t = useTranslations();
  const fields = fieldsOf(form);
  const tabs = tabsOf(form);
  const sections = (list: Section[]) =>
    list.map((section, index) => {
      // base_form.volt marks only an advanced section's title row; its fields show by
      // their own `advanced`.
      if (rule && section.type && !rule(section, model.values)) return null;
      const titled = view.advanced || !isSet(section.advanced);
      const shown = section.children.filter(
        (field) =>
          (view.advanced || !isSet(field.advanced)) &&
          (!rule || rule(field, model.values)),
      );
      return (
        <Stack key={`${section.label ?? ""}${index}`} spacing={2}>
          {titled && section.type && section.label && (
            <Typography
              variant="subtitle1"
              component="h2"
              sx={{ fontWeight: 600 }}
            >
              <Markup html={section.label} />
            </Typography>
          )}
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
      {sections(form.sections)}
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
              <Stack spacing={3}>{sections(sub.sections)}</Stack>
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
