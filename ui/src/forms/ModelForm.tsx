// A settings form over one model, as the stock settings pages build theirs from
// layout_partials/base_form.volt: mapDataToFormUI() fills it from `get`, the save button
// posts it with saveFormToEndpoint() to `set` and shows handleFormValidation()'s messages,
// and `apply` (base_apply_button.volt) saves first and reconfigures only when that worked.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import { useEffect, useState } from "react";
import { call } from "../api";
import { useTranslations } from "../i18n";
import { describe } from "./describe";
import { FormBody, revealed, type Messages, type View } from "./FormBody";
import { fromModel, toModel, type ModelData } from "./model";
import type { FormDefinition } from "./types";

/** What `set` and `add` answer: `saved`, or `failed` with messages by field. */
export interface Saved {
  result?: string;
  uuid?: string;
  validations?: Messages;
}

interface Props {
  form: FormDefinition;
  get: string;
  set: string;
  apply?: string;
}

export function ModelForm({ form, get, set, apply }: Props) {
  const t = useTranslations();
  const [model, setModel] = useState<ModelData>();
  const [errors, setErrors] = useState<Messages>({});
  const [view, setView] = useState<View>({
    advanced: false,
    help: false,
    tab: 0,
  });
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string>();
  useEffect(() => {
    call<unknown>("GET", get).then(
      (data) => setModel(fromModel(data, form)),
      (error: unknown) => setFailure(describe(error)),
    );
  }, [get, form]);

  const run = async (current: ModelData) => {
    setBusy(true);
    setFailure(undefined);
    try {
      const answer = await call<Saved>(
        "POST",
        set,
        toModel(form, current.values),
      );
      if (answer.validations !== undefined) {
        setErrors(answer.validations);
        setView((view) => revealed(form, view, answer.validations ?? {}));
        return;
      }
      setErrors({});
      if (apply) await call<unknown>("POST", apply, {});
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
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={3}>
        <FormBody
          form={form}
          model={model}
          errors={errors}
          view={view}
          onView={setView}
          onChange={(id, value) =>
            setModel({ ...model, values: { ...model.values, [id]: value } })
          }
        />
        {failure && <Alert severity="error">{failure}</Alert>}
        <Box>
          <Button
            variant="contained"
            disabled={busy}
            onClick={() => void run(model)}
            endIcon={busy ? <CircularProgress size={16} /> : null}
          >
            {apply ? t("Apply") : t("Save")}
          </Button>
        </Box>
      </Stack>
    </Paper>
  );
}
