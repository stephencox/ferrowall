// A settings form over one model, as the stock settings pages build theirs from
// layout_partials/base_form.volt: mapDataToFormUI() fills it from `get`, the save button
// posts it with saveFormToEndpoint() to `set` and shows handleFormValidation()'s messages,
// and `apply` (base_apply_button.volt) saves first and reconfigures only when that worked.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import CircularProgress from "@mui/material/CircularProgress";
import FormControlLabel from "@mui/material/FormControlLabel";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import Typography from "@mui/material/Typography";
import { useEffect, useState } from "react";
import { ApiError, call } from "../api";
import { useTranslations } from "../i18n";
import { Field } from "./Field";
import { Markup } from "./markup";
import { fieldsOf, fromModel, subtabs, toModel, type ModelData } from "./model";
import {
  isSet,
  type FieldValue,
  type FormDefinition,
  type Section,
} from "./types";

type Messages = Record<string, string | string[]>;

interface Saved {
  result?: string;
  validations?: Messages;
}

interface Props {
  form: FormDefinition;
  get: string;
  set: string;
  apply?: string;
}

/** The form's tabs as title and form, subtabs listed under their tab's title. */
function tabsOf(form: FormDefinition): [string, FormDefinition][] {
  return (form.tabs ?? []).flatMap((tab): [string, FormDefinition][] =>
    Array.isArray(tab)
      ? [[tab[1], tab[2]]]
      : subtabs(tab.subtabs).map(([, title, sub]) => [
          `${tab[1]}: ${title}`,
          sub,
        ]),
  );
}

function describe(error: unknown): string {
  return error instanceof ApiError
    ? `HTTP ${error.status}`
    : error instanceof Error
      ? error.message
      : String(error);
}

export function ModelForm({ form, get, set, apply }: Props) {
  const t = useTranslations();
  const [model, setModel] = useState<ModelData>();
  const [errors, setErrors] = useState<Messages>({});
  const [advanced, setAdvanced] = useState(false);
  const [help, setHelp] = useState(false);
  const [tab, setTab] = useState(0);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string>();
  useEffect(() => {
    call<unknown>("GET", get).then(
      (data) => setModel(fromModel(data, form)),
      (error: unknown) => setFailure(describe(error)),
    );
  }, [get, form]);
  const tabs = tabsOf(form);
  const fields = fieldsOf(form);

  /** handleFormValidation(): the messages under their fields, and those fields in view. */
  const show = (messages: Messages) => {
    setErrors(messages);
    const failed = fields.filter((field) => field.id in messages);
    if (failed.some((field) => isSet(field.advanced))) setAdvanced(true);
    const first = failed[0];
    if (first) {
      const at = tabs.findIndex(([, sub]) =>
        fieldsOf(sub).some((field) => field.id === first.id),
      );
      if (at !== -1) setTab(at);
    }
  };

  const save = async (): Promise<boolean> => {
    if (!model) return false;
    const answer = await call<Saved>("POST", set, toModel(form, model.values));
    if (answer.validations !== undefined) {
      show(answer.validations);
      return false;
    }
    setErrors({});
    return true;
  };

  const run = async () => {
    setBusy(true);
    setFailure(undefined);
    try {
      if ((await save()) && apply) await call<unknown>("POST", apply, {});
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };

  if (!model)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  const change = (id: string) => (value: FieldValue) =>
    setModel({ ...model, values: { ...model.values, [id]: value } });
  const sections = (sectionList: Section[]) =>
    sectionList.map((section, index) => {
      const shown = section.children.filter(
        (field) => advanced || !isSet(field.advanced),
      );
      if (!advanced && isSet(section.advanced)) return null;
      return (
        <Stack key={`${section.label ?? ""}${index}`} spacing={2}>
          {section.type && section.label && (
            <Typography
              variant="subtitle1"
              component="h2"
              sx={{ fontWeight: 600 }}
            >
              <Markup html={section.label} />
            </Typography>
          )}
          {shown.map((field) => (
            <Field
              key={field.id}
              field={field}
              value={model.values[field.id] ?? ""}
              options={model.options[field.id]}
              placeholder={model.placeholders[field.id]}
              error={errors[field.id]}
              showHelp={help}
              onChange={change(field.id)}
            />
          ))}
        </Stack>
      );
    });
  const anyAdvanced = fields.some((field) => isSet(field.advanced));
  const anyHelp = fields.some((field) => isSet(field.help));
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={3}>
        {(anyAdvanced || anyHelp) && (
          <Stack direction="row" sx={{ justifyContent: "space-between" }}>
            <Box>
              {anyAdvanced && (
                <FormControlLabel
                  label={t("advanced mode")}
                  control={
                    <Checkbox
                      checked={advanced}
                      onChange={(event) => setAdvanced(event.target.checked)}
                    />
                  }
                />
              )}
            </Box>
            {anyHelp && (
              <FormControlLabel
                label={t("full help")}
                control={
                  <Checkbox
                    checked={help}
                    onChange={(event) => setHelp(event.target.checked)}
                  />
                }
              />
            )}
          </Stack>
        )}
        {sections(form.sections)}
        {tabs.length > 0 && (
          <>
            <Tabs value={tab} onChange={(_, next: number) => setTab(next)}>
              {tabs.map(([title]) => (
                <Tab key={title} label={title} />
              ))}
            </Tabs>
            {tabs.map(([title, sub], index) => (
              <Box key={title} hidden={index !== tab} role="tabpanel">
                <Stack spacing={3}>{sections(sub.sections)}</Stack>
              </Box>
            ))}
          </>
        )}
        {failure && <Alert severity="error">{failure}</Alert>}
        <Box>
          <Button
            variant="contained"
            disabled={busy}
            onClick={() => void run()}
            endIcon={busy ? <CircularProgress size={16} /> : null}
          >
            {apply ? t("Apply") : t("Save")}
          </Button>
        </Box>
      </Stack>
    </Paper>
  );
}
