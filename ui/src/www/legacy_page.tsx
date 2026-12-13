// What the legacy pages' views share: the page's GET and save over /ferrowall/www/<page>
// (re-read after a save; a refused one shows PHP's input errors), the table head with
// "full help", a labelled row with its help, and the "Advanced" button that reveals a
// section, as `opnsense_standard_table_form` pages draw them.
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import FormControlLabel from "@mui/material/FormControlLabel";
import Stack from "@mui/material/Stack";
import Switch from "@mui/material/Switch";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import Typography from "@mui/material/Typography";
import { useEffect, useState, type ReactNode } from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { useRequest } from "../request";
import { InputErrors } from "./InputErrors";
import {
  STACKED_CELL,
  STACKED_HEAD,
  STACKED_ROW,
  STICKY_SAVE,
  WRAP_HELP,
  stackedLabel,
} from "../table/stack";

export interface Answer {
  result: "saved" | "failed";
  /** The page's message after a save. */
  savemsg?: string;
  failed_steps?: string[];
  input_errors?: string[];
}

/** A legacy page's data, the form's values read from it (`values`), and its save:
 * `save()` posts the form, then reads the page (and the values) again. */
export function useLegacyPage<Data, Values>(
  page: string,
  values: (data: Data) => Values,
) {
  const [data, setData] = useState<Data>();
  const [current, setCurrent] = useState<Values>();
  // Counts the page's reads after saves: each reads the page again (and the page draws
  // its form anew, keyed by it).
  const [reads, setReads] = useState(0);
  const [busy, setBusy] = useState(false);
  const [answer, setAnswer] = useState<Answer>();
  const [failure, setFailure] = useState<string>();
  const [request] = useRequest({ page, values, reads });
  useEffect(() => {
    const { page, values } = request;
    call<Data>("GET", page).then(
      (found) => {
        setData(found);
        setCurrent(values(found));
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, [request]);
  const save = async (form: Record<string, unknown>) => {
    setBusy(true);
    setFailure(undefined);
    try {
      const sent = await call<Answer>("POST", page, form);
      setAnswer(sent);
      if (sent.result === "saved") setReads((count) => count + 1);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };
  return { data, current, setCurrent, reads, busy, answer, failure, save };
}

/** The page's messages: PHP's input errors, the steps that failed, a request's failure. */
export function Messages({
  answer,
  failure,
}: {
  answer?: Answer;
  failure?: string;
}) {
  return (
    <>
      {(answer?.input_errors ?? []).length > 0 && (
        <InputErrors errors={answer?.input_errors ?? []} />
      )}
      {answer?.result === "saved" && (answer.failed_steps ?? []).length > 0 && (
        <Alert severity="warning">
          {(answer.failed_steps ?? []).join(", ")}
        </Alert>
      )}
      {failure && <Alert severity="error">{failure}</Alert>}
    </>
  );
}

/** The table's head: the form's title and the "full help" switch. */
export function FormHead({
  title,
  showHelp,
  onShowHelp,
}: {
  title: string;
  showHelp: boolean;
  onShowHelp: (shown: boolean) => void;
}) {
  const t = useTranslations();
  return (
    <TableHead sx={STACKED_HEAD}>
      <TableRow sx={STACKED_ROW}>
        <TableCell sx={stackedLabel("22%")}>
          <Typography component="strong" sx={{ fontWeight: 600 }}>
            {title}
          </Typography>
        </TableCell>
        <TableCell align="right" sx={STACKED_CELL}>
          <FormControlLabel
            label={t("full help")}
            labelPlacement="start"
            control={
              <Switch
                size="small"
                checked={showHelp}
                onChange={(event) => onShowHelp(event.target.checked)}
              />
            }
          />
        </TableCell>
      </TableRow>
    </TableHead>
  );
}

/** A form row: its title, its controls, and its help when "full help" is on. */
export function Row({
  title,
  help,
  showHelp,
  children,
}: {
  title: string;
  help?: ReactNode;
  showHelp: boolean;
  children: ReactNode;
}) {
  return (
    <TableRow sx={STACKED_ROW}>
      <TableCell sx={{ ...stackedLabel("22%"), verticalAlign: "top" }}>
        {title}
      </TableCell>
      <TableCell sx={STACKED_CELL}>
        {children}
        {help && showHelp && (
          <Typography
            variant="body2"
            color="text.secondary"
            component="div"
            sx={WRAP_HELP}
          >
            {help}
          </Typography>
        )}
      </TableCell>
    </TableRow>
  );
}

/** The "Advanced" button and its caption, replaced by `children` once pressed. */
export function Advanced({
  caption,
  open,
  children,
}: {
  caption: string;
  open?: boolean;
  children: ReactNode;
}) {
  const t = useTranslations();
  const [shown, setShown] = useState(open ?? false);
  if (shown) return <>{children}</>;
  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
      <Button size="small" variant="outlined" onClick={() => setShown(true)}>
        {t("Advanced")}
      </Button>
      <Typography variant="body2">- {caption}</Typography>
    </Stack>
  );
}

/** The Save button, in a row that stays in reach on a phone. */
export function SaveRow({
  busy,
  onSave,
}: {
  busy: boolean;
  onSave: () => void;
}) {
  const t = useTranslations();
  return (
    <TableRow sx={{ ...STACKED_ROW, ...STICKY_SAVE }}>
      {/* Nothing to put above the button on a phone, so the empty title goes. */}
      <TableCell
        sx={{ display: { xs: "none", md: "table-cell" }, width: "22%" }}
      >
        &nbsp;
      </TableCell>
      <TableCell sx={STACKED_CELL}>
        <Button
          variant="contained"
          disabled={busy}
          onClick={onSave}
          endIcon={busy ? <CircularProgress size={16} /> : null}
        >
          {t("Save")}
        </Button>
      </TableCell>
    </TableRow>
  );
}
