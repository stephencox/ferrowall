// guiconfig.inc's print_input_errors(): a legacy page's input errors in its order, in a box
// with the stock dismiss button ("×", and "Close" for screen readers). A dismissed box
// stays hidden until a new set of errors comes.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import IconButton from "@mui/material/IconButton";
import { useState } from "react";
import { useTranslations } from "../i18n";

const hidden = {
  border: 0,
  clip: "rect(0 0 0 0)",
  height: "1px",
  margin: "-1px",
  overflow: "hidden",
  padding: 0,
  position: "absolute",
  whiteSpace: "nowrap",
  width: "1px",
} as const;

export function InputErrors({ errors }: { errors: string[] }) {
  const t = useTranslations();
  const [dismissed, setDismissed] = useState<string[]>();
  if (dismissed === errors) return null;
  return (
    <Alert
      severity="error"
      role="alert"
      action={
        <IconButton size="small" onClick={() => setDismissed(errors)}>
          <span aria-hidden="true">×</span>
          <Box component="span" sx={hidden}>
            {t("Close")}
          </Box>
        </IconButton>
      }
    >
      <p>{t("The following input errors were detected:")}</p>
      <ul>
        {errors.map((error) => (
          <li key={error}>{error}</li>
        ))}
      </ul>
    </Alert>
  );
}
