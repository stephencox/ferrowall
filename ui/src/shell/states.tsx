// What a page shows while it waits, when it has nothing, and when it fails: one look for all.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Skeleton from "@mui/material/Skeleton";
import Typography from "@mui/material/Typography";
import type { ReactNode } from "react";
import { useTranslations } from "../i18n";

/** Placeholder lines; no margins of its own, so it also fits inside a table cell. */
export function Loading({ rows = 3 }: { rows?: number }) {
  const t = useTranslations();
  return (
    <Box role="progressbar" aria-label={t("Loading")} sx={{ width: "100%" }}>
      {[...Array(rows).keys()].map((row) => (
        <Skeleton key={row} variant="text" sx={{ fontSize: "1rem" }} />
      ))}
    </Box>
  );
}

export function Failure({
  message,
  onRetry,
}: {
  message: string;
  onRetry?: () => void;
}) {
  const t = useTranslations();
  return (
    <Alert
      severity="error"
      action={
        onRetry && (
          <Button color="inherit" size="small" onClick={onRetry}>
            {t("Retry")}
          </Button>
        )
      }
    >
      {message}
    </Alert>
  );
}

export function Empty({ action }: { action?: ReactNode }) {
  const t = useTranslations();
  return (
    <Box sx={{ textAlign: "center", py: 3 }}>
      <Typography color="text.secondary">{t("No results found")}</Typography>
      {action}
    </Box>
  );
}
