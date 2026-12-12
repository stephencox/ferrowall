// The failed fields of a save, listed above the form so a phone user sees them without
// scrolling to each; every entry jumps to its field. The messages stay under the fields, as
// handleFormValidation() puts them.
import Alert from "@mui/material/Alert";
import AlertTitle from "@mui/material/AlertTitle";
import Link from "@mui/material/Link";
import { useTranslations } from "../i18n";
import { fieldsOf } from "./model";
import type { FormDefinition } from "./types";

/** The form's field labels by field id. */
export function labelsOf(form: FormDefinition): Record<string, string> {
  return Object.fromEntries(
    fieldsOf(form).flatMap((field) =>
      field.label ? [[field.id, field.label]] : [],
    ),
  );
}

export function ErrorSummary({
  errors,
  labels,
}: {
  errors: Record<string, string | string[]>;
  labels: Record<string, string>;
}) {
  const t = useTranslations();
  const ids = Object.keys(errors);
  if (ids.length === 0) return null;
  return (
    <Alert severity="error">
      <AlertTitle>{t("Errors")}</AlertTitle>
      <ul style={{ margin: 0, paddingLeft: "1.25em" }}>
        {ids.map((id) => (
          <li key={id}>
            <Link
              component="button"
              type="button"
              onClick={() => document.getElementById(id)?.focus()}
            >
              {labels[id] ?? id}
            </Link>
          </li>
        ))}
      </ul>
    </Alert>
  );
}
