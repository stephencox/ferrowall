// www/crash_reporter.php: System: Firmware: Reporter, over /ferrowall/www/crash_reporter.php.
// With a crash: its reports, and (unless this is a development deployment) the form to send
// them with a contact address and a description, or to dismiss them; without one, the
// button to report an issue anyway. Each choice posts what the stock form posts.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Divider from "@mui/material/Divider";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import { useCallback, useEffect, useState } from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";

const PAGE = "/ferrowall/www/crash_reporter.php";

interface Report {
  title: string;
  content: string;
}

interface Data {
  has_crashed: boolean;
  is_prod: boolean;
  message: string;
  pconfig: Record<string, unknown>;
  reports: Report[];
  failed_steps?: string[];
}

interface Refused {
  result: "failed";
  input_errors: string[];
}

const text = (value: unknown) => (typeof value === "string" ? value : "");

export function CrashReporter() {
  const t = useTranslations();
  const [data, setData] = useState<Data>();
  const [email, setEmail] = useState("");
  const [desc, setDesc] = useState("");
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string>();
  const [refused, setRefused] = useState<string[]>();
  const shown = useCallback((found: Data) => {
    setData(found);
    setEmail(text(found.pconfig.Email));
    setDesc(text(found.pconfig.Desc));
  }, []);
  useEffect(() => {
    call<Data>("GET", PAGE).then(shown, (error: unknown) =>
      setFailure(describe(error)),
    );
  }, [shown]);
  if (!data)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  const submit = async (choice: "yes" | "no" | "new") => {
    setBusy(true);
    setFailure(undefined);
    // The fields the form has: the description only with the report form.
    const body: Record<string, string> = { Submit: choice, Email: email };
    if (data.has_crashed && data.is_prod) body.Desc = desc;
    setRefused(undefined);
    try {
      const answer = await call<Data | Refused>("POST", PAGE, body);
      // A refused save (a read-only user) leaves the page as it was.
      if ("result" in answer) setRefused(answer.input_errors);
      else shown(answer);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };
  const button = (
    label: string,
    choice: "yes" | "no" | "new",
    variant: "contained" | "outlined",
  ) => (
    <Button
      variant={variant}
      disabled={busy}
      onClick={() => void submit(choice)}
    >
      {label}
    </Button>
  );
  const message = (
    <Typography>
      <strong>{data.message}</strong>
    </Typography>
  );
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={2}>
        {failure && <Alert severity="error">{failure}</Alert>}
        {refused && (
          <Alert severity="error" role="alert">
            <ul>
              {refused.map((error) => (
                <li key={error}>{error}</li>
              ))}
            </ul>
          </Alert>
        )}
        {(data.failed_steps ?? []).length > 0 && (
          <Alert severity="warning">
            {(data.failed_steps ?? []).join(", ")}
          </Alert>
        )}
        {data.has_crashed ? (
          <>
            <Stack
              direction="row"
              spacing={1}
              sx={{ justifyContent: "flex-end" }}
            >
              {data.is_prod &&
                button(t("Submit this report"), "yes", "contained")}
              {button(t("Dismiss this report"), "no", "outlined")}
            </Stack>
            {message}
            {data.is_prod && (
              <>
                <Typography>
                  {t(
                    "Would you like to submit this crash report to the developers?",
                  )}
                </Typography>
                <Divider />
                <Typography>
                  {t(
                    "You can help us further by adding your contact information and a problem description. Please note that providing your contact information greatly improves the chances of bugs being fixed.",
                  )}
                </Typography>
                <TextField
                  size="small"
                  name="Email"
                  placeholder={t("your@email.com")}
                  value={email}
                  onChange={(event) => setEmail(event.target.value)}
                />
                <TextField
                  multiline
                  rows={5}
                  name="Desc"
                  placeholder={t(
                    "A short problem description or steps to reproduce.",
                  )}
                  value={desc}
                  onChange={(event) => setDesc(event.target.value)}
                />
                <Divider />
                <Typography>
                  {t(
                    "Please double-check the following contents to ensure you are comfortable submitting the following information.",
                  )}
                </Typography>
              </>
            )}
            {data.reports.map((report) => (
              <Box key={report.title}>
                <Typography>{`${report.title}:`}</Typography>
                <Box
                  component="pre"
                  sx={{ whiteSpace: "pre-wrap", overflowX: "auto", m: 0 }}
                >
                  {report.content}
                </Box>
              </Box>
            ))}
          </>
        ) : (
          <>
            <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
              {button(t("Report an issue"), "new", "contained")}
            </Stack>
            {message}
          </>
        )}
      </Stack>
    </Paper>
  );
}
