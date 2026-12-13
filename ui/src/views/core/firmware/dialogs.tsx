// The page's dialogs: stdDialogInform() and stdDialogConfirm() as firmware.volt opens them,
// its BootstrapDialog confirmations, and the wait while the system reboots.
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import { useId } from "react";
import { decodeEntities } from "../../../html";
import { useTranslations } from "../../../i18n";
import { Markup } from "../../../markup";
import { usePhone } from "../../../phone";
import type { Dialog as Shown } from "./controller";

/** The message of a dialog: markup the project signed, or text. */
function Message({ text, html }: { text: string; html?: boolean }) {
  if (html) {
    // A changelog or upgrade instructions: the project's markup (htmlDecode() of the
    // escaped answer), shown through the allowlist rather than as raw HTML.
    return <Markup html={decodeEntities(text)} />;
  }
  return <div style={{ whiteSpace: "pre-wrap" }}>{decodeEntities(text)}</div>;
}

export function FirmwareDialog({
  dialog,
  onDone,
}: {
  dialog: Shown | undefined;
  onDone: () => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  const titleId = useId();
  if (!dialog) return null;
  // A list or a document (a changelog, upgrade instructions) fills a phone's screen; a
  // question or a notice stays a dialog.
  const frame = (
    title: string,
    body: React.ReactNode,
    actions?: React.ReactNode,
    long = false,
  ) => (
    <Dialog
      open
      fullScreen={long && phone}
      aria-labelledby={titleId}
      onClose={actions ? onDone : undefined}
    >
      <DialogTitle id={titleId}>{title}</DialogTitle>
      <DialogContent>{body}</DialogContent>
      {actions && <DialogActions>{actions}</DialogActions>}
    </Dialog>
  );
  switch (dialog.kind) {
    case "reboot":
      // Not closable: the page opens the GUI again once it answers.
      return frame(
        t("Performing reboot to finish this update"),
        <span>
          {t("The system is being rebooted at the moment, please wait...")}{" "}
          <CircularProgress size={14} />
        </span>,
      );
    case "list":
      return frame(
        t(dialog.title),
        <ul>
          {dialog.messages.map((message) => (
            <li key={message}>{decodeEntities(message)}</li>
          ))}
        </ul>,
        <Button onClick={onDone}>{t("Close")}</Button>,
        true,
      );
    case "confirm":
      return frame(
        t(dialog.title),
        <>
          <Message text={dialog.literal ? dialog.message : t(dialog.message)} />
          {dialog.strong !== undefined && (
            <strong>{decodeEntities(dialog.strong)}</strong>
          )}
        </>,
        <>
          <Button onClick={onDone}>{t(dialog.decline)}</Button>
          <Button
            variant="contained"
            color="warning"
            onClick={() => {
              onDone();
              dialog.onAccept();
            }}
          >
            {t(dialog.accept)}
          </Button>
        </>,
      );
    case "inform":
      return frame(
        dialog.literalTitle ? decodeEntities(dialog.title) : t(dialog.title),
        <Message
          text={
            dialog.literal || dialog.html ? dialog.message : t(dialog.message)
          }
          html={dialog.html}
        />,
        <Button
          onClick={() => {
            onDone();
            dialog.onClose?.();
          }}
        >
          {t(dialog.close)}
        </Button>,
        dialog.html,
      );
  }
}
