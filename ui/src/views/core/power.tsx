// views/OPNsense/Core/reboot.volt and halt.volt: Power's two pages. Each asks, and Yes opens
// a dialog that can't be closed and posts the action once (`ajaxCall()`); a reboot then
// waits 45 s and asks for `/` every 2.5 s (each try timing out after 2.5 s) until the box
// answers, and goes there, as rebootWait() does.
import CircularProgress from "@mui/material/CircularProgress";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { useEffect, useId, useRef, useState } from "react";
import { call } from "../../api";
import { useTranslations } from "../../i18n";

/** rebootWait()'s timings. */
const FIRST_WAIT = 45_000;
const RETRY = 2_500;

export interface PowerTexts {
  question: string;
  title: string;
  message: string;
}

/** The question, Yes and No, and the dialog Yes opens; `wait` polls for the box after. */
export function PowerConfirm({
  action,
  texts,
  wait,
}: {
  action: string;
  texts: PowerTexts;
  wait: boolean;
}) {
  const t = useTranslations();
  const titleId = useId();
  const [started, setStarted] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // Cleared when the page goes: a poll still in flight then neither retries nor redirects.
  const alive = useRef(true);
  const inFlight = useRef<AbortController | undefined>(undefined);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      if (timer.current !== undefined) clearTimeout(timer.current);
      timer.current = undefined;
      inFlight.current?.abort();
    };
  }, []);
  const poll = () => {
    if (!alive.current) return;
    const abort = new AbortController();
    inFlight.current = abort;
    const timeout = setTimeout(() => abort.abort(), RETRY);
    const retry = () => {
      if (alive.current) timer.current = setTimeout(poll, RETRY);
    };
    fetch("/", { signal: abort.signal, credentials: "same-origin" }).then(
      (response) => {
        clearTimeout(timeout);
        if (!alive.current) return;
        if (response.ok) window.location.assign("/");
        else retry();
      },
      () => {
        clearTimeout(timeout);
        retry();
      },
    );
  };
  const start = () => {
    setStarted(true);
    void call<unknown>("POST", action, {}).catch(() => undefined);
    if (wait) timer.current = setTimeout(poll, FIRST_WAIT);
  };
  return (
    <Stack spacing={2} sx={{ alignItems: "flex-start" }}>
      <Typography sx={{ fontWeight: "bold" }}>{t(texts.question)}</Typography>
      <Stack direction="row" spacing={1}>
        <Button variant="contained" disabled={started} onClick={start}>
          {t("Yes")}
        </Button>
        <Button variant="outlined" href="/">
          {t("No")}
        </Button>
      </Stack>
      <Dialog open={started} aria-labelledby={titleId}>
        <DialogTitle id={titleId}>{t(texts.title)}</DialogTitle>
        <DialogContent>
          <Typography component="span">{t(texts.message)}</Typography>
          {wait && <CircularProgress size={16} sx={{ ml: 1 }} />}
        </DialogContent>
      </Dialog>
    </Stack>
  );
}
