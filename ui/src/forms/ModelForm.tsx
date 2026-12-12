// A settings form over one model, as the stock settings pages build theirs from
// layout_partials/base_form.volt: mapDataToFormUI() fills it from `get`, the save button
// posts it with saveFormToEndpoint() to `set` and shows handleFormValidation()'s messages,
// and `apply` (base_apply_button.volt) saves first and reconfigures only when that worked.
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import { useEffect, useState, type ReactNode } from "react";
import { call } from "../api";
import { useTranslations } from "../i18n";
import { describe, refused } from "./describe";
import { ActionBar } from "./ActionBar";
import { ErrorSummary, labelsOf } from "./ErrorSummary";
import {
  FormBody,
  revealed,
  type FieldRenderer,
  type Messages,
  type Shown,
  type View,
} from "./FormBody";
import { fromModel, toModel, type ModelData } from "./model";
import type { FieldValue, FormDefinition } from "./types";

/** What `set` and `add` answer: `saved`, or `failed` with messages by field. */
export interface Saved {
  result?: string;
  uuid?: string;
  validations?: Messages;
  /** A key made for the browser only, handed back once (Trust's certificate add). */
  private_key?: string;
}

interface Props {
  form: FormDefinition;
  get: string;
  set: string;
  apply?: string;
  /** The page's rule for which fields and sections show. */
  shown?: Shown;
  /** The page's own markup for some of the fields, by field id. */
  renderers?: Record<string, FieldRenderer>;
  /** Told after Apply reconfigured (the stock button's `data_service_widget` refresh). */
  onApplied?: () => void;
}

/** The form's body and its save, for a page whose own Apply saves it first. */
export interface ModelFormState {
  body: ReactNode;
  /** Posts the form to `set`: true when it saved, false when it failed or was refused. */
  save: () => Promise<boolean>;
  /** Posts the form to `set`: its answer when it validated, for a page that reads it. */
  submit: () => Promise<Saved | undefined>;
  busy: boolean;
  /** The tab shown: the form's tabs first, then the page's `extraTabs`. */
  tab: number;
  /** How many times the user changed a field, for a page that saves on each change. */
  changes: number;
  /** Shows a field: its tab and the advanced fields, as after a failed save. */
  reveal: (id: string) => void;
  /** The messages of the last save, by field id. */
  errors: Messages;
  /** The fields' values as they stand, by field id. */
  values?: Record<string, FieldValue>;
}

export function useModelForm(
  form: FormDefinition,
  get: string,
  set: string,
  shown?: Shown,
  renderers?: Record<string, FieldRenderer>,
  extraTabs?: [string, ReactNode][],
): ModelFormState {
  const [model, setModel] = useState<ModelData>();
  const [errors, setErrors] = useState<Messages>({});
  const [view, setView] = useState<View>({
    advanced: false,
    help: false,
    tab: 0,
  });
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string>();
  const [changes, setChanges] = useState(0);
  useEffect(() => {
    call<unknown>("GET", get).then(
      (data) => setModel(fromModel(data, form)),
      (error: unknown) => setFailure(describe(error)),
    );
  }, [get, form]);

  const submit = async (): Promise<Saved | undefined> => {
    if (!model) return undefined;
    setBusy(true);
    setFailure(undefined);
    try {
      const answer = await call<Saved>(
        "POST",
        set,
        toModel(form, model.values),
      );
      if (answer.validations !== undefined) {
        setErrors(answer.validations);
        setView((view) => revealed(form, view, answer.validations ?? {}));
        return undefined;
      }
      setErrors({});
      return answer;
    } catch (error: unknown) {
      setFailure(describe(error));
      return undefined;
    } finally {
      setBusy(false);
    }
  };
  const save = async () => (await submit()) !== undefined;

  const body = !model ? (
    failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    )
  ) : (
    <>
      <FormBody
        form={form}
        model={model}
        errors={errors}
        view={view}
        onView={setView}
        shown={shown}
        renderers={renderers}
        extraTabs={extraTabs}
        onChange={(id, value) => {
          setChanges((count) => count + 1);
          setModel((current) =>
            current
              ? { ...current, values: { ...current.values, [id]: value } }
              : current,
          );
        }}
      />
      {failure && <Alert severity="error">{failure}</Alert>}
    </>
  );
  return {
    body,
    save,
    submit,
    busy,
    tab: view.tab,
    changes,
    errors,
    reveal: (id) => setView((view) => revealed(form, view, { [id]: "" })),
    values: model?.values,
  };
}

export function ModelForm({
  form,
  get,
  set,
  apply,
  shown,
  renderers,
  onApplied,
}: Props) {
  const t = useTranslations();
  const { body, save, busy, errors, reveal } = useModelForm(
    form,
    get,
    set,
    shown,
    renderers,
  );
  const [applying, setApplying] = useState(false);
  const [failure, setFailure] = useState<string>();
  const [warning, setWarning] = useState<string>();
  const run = async () => {
    setFailure(undefined);
    setWarning(undefined);
    setApplying(true);
    try {
      if ((await save()) && apply) {
        setWarning(refused(await call<unknown>("POST", apply, {})));
        onApplied?.();
      }
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setApplying(false);
    }
  };
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={3}>
        <ErrorSummary
          errors={errors}
          labels={labelsOf(form)}
          onSelect={reveal}
        />
        {body}
        {failure && <Alert severity="error">{failure}</Alert>}
        {warning && <Alert severity="warning">{warning}</Alert>}
        <ActionBar>
          <Button
            variant="contained"
            disabled={busy || applying}
            onClick={() => void run()}
            endIcon={busy || applying ? <CircularProgress size={16} /> : null}
          >
            {apply ? t("Apply") : t("Save")}
          </Button>
        </ActionBar>
      </Stack>
    </Paper>
  );
}
