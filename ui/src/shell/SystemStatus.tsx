// www/js/opnsense_status.js: the system status every page's header shows. The status is
// asked with the page's path (`/api/core/system/status`), as Status.updateStatus() does on
// each page load; StatusIcon colours the header's dot by the top status, StatusDialog lists
// what is pending (not OK, not a banner) with a dismiss button for what isn't persistent
// (`dismiss_status`, posted as a form, then the status asked again), and StatusBanner shows
// the first banner above the page. A refused or failed status leaves the dot inert.
// Messages are the API's text (decoded, never parsed as markup).
import CircleIcon from "@mui/icons-material/Circle";
import CloseIcon from "@mui/icons-material/Close";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import IconButton from "@mui/material/IconButton";
import Link from "@mui/material/Link";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { useEffect, useId, useState } from "react";
import { form } from "../api";
import { decodeEntities } from "../html";
import { useTranslations } from "../i18n";
import { usePhone } from "../phone";
import { useRequest } from "../request";

const STATUS = "/api/core/system/status";
const DISMISS = "/api/core/system/dismiss_status";

/** One pending entry, as the status action gives it. */
export interface Subsystem {
  title: string;
  statusCode: number;
  message: string;
  location: string | null;
  timestamp: number | null;
  persistent: boolean;
  isBanner: boolean;
  priority: number;
  status: string;
  age?: string;
}

/** The status action's answer, `subsystems` always an object (updateStatus() makes it one). */
export interface Status {
  metadata: {
    system: { status: string | number; message: string; title: string };
    translations: { dialogTitle: string; dialogCloseButton: string };
  };
  subsystems: Record<string, Subsystem>;
}

/** The answer with its texts decoded and `subsystems` an object. */
function read(answer: Status): Status {
  const raw: unknown = answer.subsystems;
  const listed =
    raw && typeof raw === "object" && !Array.isArray(raw)
      ? (raw as Record<string, Subsystem>)
      : {};
  const subsystems = Object.fromEntries(
    Object.entries(listed).map(([name, entry]) => [
      name,
      {
        ...entry,
        title: decodeEntities(String(entry.title ?? "")),
        message: decodeEntities(String(entry.message ?? "")),
        ...(entry.age !== undefined ? { age: decodeEntities(entry.age) } : {}),
      },
    ]),
  );
  const { translations } = answer.metadata;
  return {
    metadata: {
      ...answer.metadata,
      translations: {
        dialogTitle: decodeEntities(translations.dialogTitle),
        dialogCloseButton: decodeEntities(translations.dialogCloseButton),
      },
    },
    subsystems,
  };
}

/** The status for the page at `path`, asked again on each new path and on `reload()`. */
export function useSystemStatus(path: string): {
  status?: Status;
  refused: boolean;
  reload: () => void;
} {
  // The answer with the path it was asked for: another page's status (its banner above all)
  // isn't shown while the new page's is on its way.
  const [found, setFound] = useState<{
    path: string;
    status?: Status;
    refused: boolean;
  }>({ path, refused: false });
  const [request, reload] = useRequest({ path });
  useEffect(() => {
    let current = true;
    const { path } = request;
    const query = new URLSearchParams({ path }).toString();
    // Not through call(): the ACL answers a user without System: Status with a redirect,
    // and a manual redirect leaves the browser's follow-up request to "/" pending. Here a
    // redirect is an error, so a refusal (or a signed-out session) only leaves the dot inert.
    fetch(`${STATUS}?${query}`, {
      headers: { Accept: "application/json" },
      credentials: "same-origin",
      redirect: "error",
    })
      .then((response) =>
        response.ok
          ? (response.json() as Promise<unknown>)
          : Promise.reject(new Error()),
      )
      .then(
        (answer) => {
          // An answer without the metadata (no status at all) is as good as a refusal.
          const valid =
            typeof answer === "object" &&
            answer !== null &&
            "metadata" in answer;
          if (current)
            setFound(
              valid
                ? { path, status: read(answer as Status), refused: false }
                : { path, refused: true },
            );
        },
        () => {
          if (current) setFound({ path, refused: true });
        },
      );
    return () => {
      current = false;
    };
  }, [request]);
  if (found.path !== path) return { refused: false, reload };
  return { status: found.status, refused: found.refused, reload };
}

/** StatusIcon's colours: danger, warning, info, else muted. */
function colour(status: string | number | undefined) {
  if (status === "ERROR") return "error";
  if (status === "WARNING") return "warning";
  if (status === "NOTICE") return "info";
  return "disabled";
}

const pending = (status: Status | undefined) =>
  Object.entries(status?.subsystems ?? {}).filter(
    ([, entry]) => entry.status !== "OK" && !entry.isBanner,
  );

/** The header's dot and the dialog it opens. */
export function StatusDot({
  status,
  refused,
  onDismissed,
}: {
  status?: Status;
  refused: boolean;
  onDismissed: () => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  const titleId = useId();
  const [open, setOpen] = useState(false);
  const top = status?.metadata.system.status;
  const entries = pending(status);
  const dismiss = async (name: string) => {
    await form(DISMISS, { subject: name });
    onDismissed();
  };
  return (
    <>
      <IconButton
        size="small"
        color="inherit"
        aria-label={t("Show system status")}
        title={t("Show system status")}
        data-status={
          refused ? "refused" : typeof top === "number" ? "OK" : (top ?? "")
        }
        sx={{ cursor: refused || !status ? "default" : "pointer" }}
        onClick={() => {
          if (!refused && status) setOpen(true);
        }}
      >
        <CircleIcon fontSize="small" color={colour(top)} />
      </IconButton>
      {status && (
        <Dialog
          fullScreen={phone}
          open={open}
          onClose={() => setOpen(false)}
          aria-labelledby={titleId}
          fullWidth
        >
          <DialogTitle id={titleId}>
            {status.metadata.translations.dialogTitle}
          </DialogTitle>
          <DialogContent>
            <Stack spacing={1}>
              {entries.length === 0 && (
                <Paper variant="outlined" sx={{ p: 1.5 }}>
                  <Typography variant="h6" component="h4">
                    <CircleIcon
                      fontSize="small"
                      sx={{ color: "text.disabled" }}
                      aria-hidden
                    />{" "}
                    System
                  </Typography>
                  <Typography>No pending messages.</Typography>
                </Paper>
              )}
              {entries.map(([name, entry]) => {
                const body = (
                  <>
                    <Typography variant="h6" component="h4">
                      <CircleIcon
                        fontSize="small"
                        color={colour(entry.status)}
                      />{" "}
                      {entry.title}
                      {entry.age !== undefined && (
                        <Typography component="small" variant="body2">
                          {" "}
                          ({entry.age})
                        </Typography>
                      )}
                    </Typography>
                    <Typography sx={{ whiteSpace: "pre-wrap" }}>
                      {entry.message}
                    </Typography>
                  </>
                );
                return (
                  <Paper
                    key={name}
                    variant="outlined"
                    sx={{ p: 1.5, display: "flex", alignItems: "flex-start" }}
                  >
                    <Box sx={{ flexGrow: 1, minWidth: 0 }}>
                      {entry.location ? (
                        <Link
                          href={entry.location}
                          underline="none"
                          color="inherit"
                        >
                          {body}
                        </Link>
                      ) : (
                        body
                      )}
                    </Box>
                    {!entry.persistent && (
                      <IconButton
                        size="small"
                        aria-label={t("Dismiss")}
                        onClick={() => void dismiss(name)}
                      >
                        <CloseIcon fontSize="small" />
                      </IconButton>
                    )}
                  </Paper>
                );
              })}
            </Stack>
          </DialogContent>
          <DialogActions>
            <Button onClick={() => setOpen(false)}>
              {status.metadata.translations.dialogCloseButton}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </>
  );
}

/** StatusBanner: the first pending banner, above the page. */
export function StatusBanner({ status }: { status?: Status }) {
  const banner = Object.values(status?.subsystems ?? {}).find(
    (entry) => entry.status !== "OK" && entry.isBanner,
  );
  if (!banner) return null;
  const severity =
    banner.status === "ERROR"
      ? "error"
      : banner.status === "WARNING"
        ? "warning"
        : "info";
  return (
    <Alert severity={severity} sx={{ mb: 2 }}>
      {banner.message}
    </Alert>
  );
}
