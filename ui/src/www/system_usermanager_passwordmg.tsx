// www/system_usermanager_passwordmg.php: Lobby › Password, over
// /ferrowall/www/system_usermanager_passwordmg.php: the old password, the new one twice and
// the user's language, saved with the page's message (or PHP's input errors); the
// page's own notice first (a forced password change, `?savemsg=`); and, for a member of
// the groups `user_allow_gen_token` names, "Request new OTP seed", which asks first and
// then shows the new seed's QR code (a cross when refused).
import CloseIcon from "@mui/icons-material/Close";
import ConfirmationNumberIcon from "@mui/icons-material/ConfirmationNumber";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import { useState } from "react";
import { call } from "../api";
import { Choice } from "../forms/Choice";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { QrCode } from "../QrCode";
import { FormHead, Messages, Row, SaveRow, useLegacyPage } from "./legacy_page";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_HEAD,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
} from "../table/stack";

const PAGE = "/ferrowall/www/system_usermanager_passwordmg.php";

interface Data {
  pconfig: { language: string | null };
  savemsg: string | null;
  languages: Record<string, string>;
  user_allow_gen_token: boolean;
}

interface Values {
  passwordfld0: string;
  passwordfld1: string;
  passwordfld2: string;
  language: string;
}

function values(data: Data): Values {
  return {
    passwordfld0: "",
    passwordfld1: "",
    passwordfld2: "",
    language: data.pconfig.language ?? "",
  };
}

interface Seed {
  status: "ok" | "failed";
  otp_seed_url?: string;
}

/** The OTP box: the button, its question, then the code or a cross. */
function OtpSeed() {
  const t = useTranslations();
  const [asking, setAsking] = useState(false);
  const [seed, setSeed] = useState<Seed>();
  const [failure, setFailure] = useState<string>();
  const request = async () => {
    setAsking(false);
    try {
      setSeed(await call<Seed>("POST", PAGE, { request_otp_seed: "1" }));
    } catch (error: unknown) {
      setFailure(describe(error));
      setSeed({ status: "failed" });
    }
  };
  return (
    <Paper sx={{ mt: 2 }}>
      <Table sx={STACKED_TABLE} size="small">
        <TableHead sx={STACKED_HEAD}>
          <TableRow sx={STACKED_ROW}>
            <TableCell sx={stackedLabel("22%")}>
              <Typography component="strong" sx={{ fontWeight: 600 }}>
                {t("OTP")}
              </Typography>
            </TableCell>
            <TableCell sx={{ display: { xs: "none", md: "table-cell" } }} />
          </TableRow>
        </TableHead>
        <TableBody sx={STACKED_BODY}>
          <TableRow sx={STACKED_ROW}>
            <TableCell sx={stackedLabel()}>
              {t("Request new OTP seed")}
            </TableCell>
            <TableCell sx={STACKED_CELL}>
              {!seed && (
                <IconButton
                  color="primary"
                  aria-label={t("Request new OTP seed")}
                  onClick={() => setAsking(true)}
                >
                  <ConfirmationNumberIcon />
                </IconButton>
              )}
              {seed?.status === "ok" && seed.otp_seed_url && (
                <QrCode text={seed.otp_seed_url} label={t("OTP")} cell={3} />
              )}
              {seed && seed.status !== "ok" && (
                <CloseIcon data-testid="otp-failed" sx={{ fontSize: 56 }} />
              )}
              {failure && <Alert severity="error">{failure}</Alert>}
            </TableCell>
          </TableRow>
        </TableBody>
      </Table>
      <Dialog open={asking} onClose={() => setAsking(false)}>
        <DialogTitle>{t("OTP")}</DialogTitle>
        <DialogContent>
          {t(
            "Are you sure you want to request a new OTP token? The previous token will not be valid after this action.",
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAsking(false)}>{t("No")}</Button>
          <Button
            color="error"
            variant="contained"
            onClick={() => void request()}
          >
            {t("Yes")}
          </Button>
        </DialogActions>
      </Dialog>
    </Paper>
  );
}

export function SystemUsermanagerPasswordmg() {
  const t = useTranslations();
  const { data, current, setCurrent, busy, answer, failure, save } =
    useLegacyPage<Data, Values>(PAGE, values);
  const [showHelp, setShowHelp] = useState(false);
  if (!data || !current)
    return failure ? <Messages failure={failure} /> : <LinearProgress />;
  const set = (key: keyof Values, value: string) =>
    setCurrent({ ...current, [key]: value });
  const message =
    answer?.result === "saved" ? answer.savemsg : (data.savemsg ?? undefined);
  const password = (key: keyof Values, label: string) => (
    <Row title={label} showHelp={showHelp}>
      <TextField
        size="small"
        type="password"
        autoComplete="new-password"
        label={label}
        value={current[key]}
        onChange={(event) => set(key, event.target.value)}
      />
    </Row>
  );
  return (
    <Box>
      <Stack spacing={1} sx={{ mb: 2 }}>
        <Messages answer={answer} failure={failure} />
        {message && <Alert severity="info">{message}</Alert>}
      </Stack>
      <Paper>
        <Table sx={STACKED_TABLE} size="small">
          <FormHead
            title={t("User Settings")}
            showHelp={showHelp}
            onShowHelp={setShowHelp}
          />
          <TableBody sx={STACKED_BODY}>
            {password("passwordfld0", t("Old password"))}
            {password("passwordfld1", t("New password"))}
            {password("passwordfld2", t("Confirmation"))}
            <Row
              title={t("Language")}
              showHelp={showHelp}
              help={t("Choose a language for the web GUI.")}
            >
              <Choice
                label={t("Language")}
                value={current.language}
                options={[
                  ["", t("System defaults")],
                  ...Object.entries(data.languages),
                ]}
                onChange={(value) => set("language", value)}
              />
            </Row>
            <SaveRow
              busy={busy}
              onSave={() => void save({ ...current, save: "Save" })}
            />
          </TableBody>
        </Table>
      </Paper>
      {data.user_allow_gen_token && <OtpSeed />}
    </Box>
  );
}
