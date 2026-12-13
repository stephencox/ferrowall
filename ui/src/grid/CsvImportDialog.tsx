// SimpleFileUploadDlg (opnsense_bootgrid_plugin.js): a CSV file posted to an import
// endpoint as `payload`, and what the import refused, by line and field.
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import Stack from "@mui/material/Stack";
import { useId, useState } from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { usePhone } from "../phone";

/** `SimpleFileUploadDlg`: a CSV file sent as `payload`, and what the import found. */
export function CsvImportDialog({
  open,
  title,
  endpoint,
  onClose,
  onDone,
}: {
  open: boolean;
  title: string;
  /** Where the file goes, as the button's `data-endpoint`. */
  endpoint: string;
  onClose: () => void;
  onDone: () => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  const titleId = useId();
  const inputId = useId();
  const [content, setContent] = useState<string>();
  const [result, setResult] = useState<{
    validations?: {
      sequence: number | null;
      message: string;
      field?: string;
    }[];
  }>();
  const [failure, setFailure] = useState<string>();
  const send = async () => {
    try {
      const answer = await call<typeof result>("POST", endpoint, {
        payload: content ?? "",
      });
      setResult(answer);
      if (!answer?.validations?.length) {
        onDone();
        onClose();
      }
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };
  return (
    <Dialog
      fullScreen={phone}
      open={open}
      onClose={onClose}
      aria-labelledby={titleId}
    >
      <DialogTitle id={titleId}>{title}</DialogTitle>
      <DialogContent>
        <Stack spacing={2}>
          <label htmlFor={inputId}>{t("File")}</label>
          <input
            id={inputId}
            type="file"
            accept=".csv,text/csv"
            onChange={(event) => {
              const file = event.target.files?.[0];
              if (file) void file.text().then(setContent);
            }}
          />
          {(result?.validations ?? []).map((validation) => (
            <Alert
              key={`${validation.sequence}:${validation.field}:${validation.message}`}
              severity="error"
            >
              {validation.sequence !== null
                ? `${validation.sequence + 1}: `
                : ""}
              {validation.field ? `${validation.field}: ` : ""}
              {validation.message}
            </Alert>
          ))}
          {failure && <Alert severity="error">{failure}</Alert>}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t("Cancel")}</Button>
        <Button
          variant="contained"
          disabled={content === undefined}
          onClick={() => void send()}
        >
          {t("Import")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
