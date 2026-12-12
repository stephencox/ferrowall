// A grid's edit dialog (layout_partials/base_dialog.volt): the item from `get`, saved to
// `save` with saveFormToEndpoint(); the dialog stays open with the messages when the save
// fails, and closes when it worked.
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import TextField from "@mui/material/TextField";
import LinearProgress from "@mui/material/LinearProgress";
import useMediaQuery from "@mui/material/useMediaQuery";
import { useTheme } from "@mui/material/styles";
import { useEffect, useId, useRef, useState } from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import {
  FormBody,
  revealed,
  type FieldRenderer,
  type Messages,
  type Opened,
  type Shown,
  type View,
} from "../forms/FormBody";
import { ErrorSummary, labelsOf } from "../forms/ErrorSummary";
import { fromModel, toModel, type ModelData } from "../forms/model";
import type { Saved } from "../forms/ModelForm";
import type { FieldValue, FormDefinition } from "../forms/types";
import { useTranslations } from "../i18n";

interface Props {
  title: string;
  form: FormDefinition;
  get: string;
  save: string;
  onClose: () => void;
  /** Told the save's answer (a page may read more from it, as cert.volt's key download). */
  onSaved: (answer: Saved) => void;
  shown?: Shown;
  opened?: Opened;
  renderers?: Record<string, FieldRenderer>;
  /** Values a new item starts with in place of the server's defaults (a page's
   * `opnsense_bootgrid_mapped` handler setting them on add). */
  defaults?: Record<string, FieldValue>;
}

export function EditDialog({
  title,
  form,
  get,
  save,
  onClose,
  onSaved,
  shown,
  opened,
  renderers,
  defaults,
}: Props) {
  const t = useTranslations();
  const theme = useTheme();
  // Below `sm` the dialog fills the screen. The state is this component's, above the Dialog,
  // and Dialog keeps its content mounted when `fullScreen` flips, so rotating keeps the input.
  const phone = !useMediaQuery(theme.breakpoints.up("sm"), {
    defaultMatches: true,
    noSsr: true,
  });
  const titleId = useId();
  const [model, setModel] = useState<ModelData>();
  const [errors, setErrors] = useState<Messages>({});
  // 26.7.10's "Search form" (initFormSearchUI()).
  const [search, setSearch] = useState("");
  const [view, setView] = useState<View>({
    advanced: false,
    help: false,
    tab: 0,
  });
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string>();
  // The values a new item starts with, as the dialog opened: a page's later renders don't
  // load the item again.
  const presets = useRef(defaults);
  useEffect(() => {
    call<unknown>("GET", get).then(
      (data) => {
        const loaded = fromModel(data, form);
        const preset = presets.current;
        setModel(
          preset
            ? { ...loaded, values: { ...loaded.values, ...preset } }
            : loaded,
        );
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, [get, form]);

  const submit = async (current: ModelData) => {
    setBusy(true);
    setFailure(undefined);
    try {
      const answer = await call<Saved>(
        "POST",
        save,
        toModel(form, current.values),
      );
      if (answer.validations !== undefined) {
        // A failed validation clears the form search, so every message shows.
        setSearch("");
        setErrors(answer.validations);
        setView((current) => revealed(form, current, answer.validations ?? {}));
        return;
      }
      onSaved(answer);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open
      onClose={onClose}
      fullWidth
      fullScreen={phone}
      maxWidth="md"
      aria-labelledby={titleId}
    >
      <DialogTitle
        // Its own id: the dialog is named by the title alone, not the search box.
        id={`${titleId}-bar`}
        sx={{ display: "flex", alignItems: "center", gap: 2 }}
      >
        <span id={titleId} style={{ flexGrow: 1 }}>
          {title}
        </span>
        <TextField
          type="search"
          size="small"
          placeholder={t("Search form")}
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          slotProps={{ htmlInput: { "aria-label": t("Search form") } }}
        />
      </DialogTitle>
      <DialogContent dividers>
        <ErrorSummary
          errors={errors}
          labels={labelsOf(form)}
          onSelect={(id) => {
            setSearch("");
            setView((current) => revealed(form, current, { [id]: "" }));
          }}
        />
        {model ? (
          <FormBody
            form={form}
            model={model}
            errors={errors}
            view={view}
            onView={setView}
            shown={shown}
            opened={opened}
            search={search}
            renderers={renderers}
            onChange={(id, value) =>
              // From the latest values: a page's renderer may change several fields at once.
              setModel((current) =>
                current
                  ? { ...current, values: { ...current.values, [id]: value } }
                  : current,
              )
            }
          />
        ) : (
          !failure && <LinearProgress />
        )}
        {failure && <Alert severity="error">{failure}</Alert>}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t("Cancel")}</Button>
        <Button
          variant="contained"
          disabled={!model || busy}
          onClick={() => model && void submit(model)}
          endIcon={busy ? <CircularProgress size={16} /> : null}
        >
          {t("Save")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
