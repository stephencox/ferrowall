// The failed fields of a save, listed above the form so a phone user sees them without
// scrolling to each; every entry jumps to its field. The messages stay under the fields, as
// handleFormValidation() puts them.
import Alert from "@mui/material/Alert";
import AlertTitle from "@mui/material/AlertTitle";
import Link from "@mui/material/Link";
import { useEffect, useRef, useState } from "react";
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
  onSelect,
}: {
  errors: Record<string, string | string[]>;
  labels: Record<string, string>;
  /** Told which field an entry was chosen for, so the form can show it (its tab, the
   * advanced fields, a cleared search) before the field is focused. */
  onSelect?: (id: string) => void;
}) {
  const t = useTranslations();
  const [target, setTarget] = useState<string>();
  // After the render that revealed the field: a hidden panel can't take focus.
  useEffect(() => {
    if (target === undefined) return;
    const field = document.getElementById(target);
    // A field shown as text (an `info` row) can't be focused; bring it into view instead.
    field?.focus();
    field?.scrollIntoView?.({ block: "center" });
    setTarget(undefined);
  }, [target]);
  const ids = Object.keys(errors);
  // A failed save brings the summary into view and focus, once: at the top of a long phone
  // dialog it is otherwise off screen. Later renders with errors still shown leave focus be.
  const failed = ids.length > 0;
  const alert = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!failed) return;
    alert.current?.focus();
    alert.current?.scrollIntoView?.({ block: "nearest" });
  }, [failed]);
  if (!failed) return null;
  return (
    <Alert severity="error" ref={alert} tabIndex={-1}>
      <AlertTitle>{t("Errors")}</AlertTitle>
      <ul style={{ margin: 0, paddingLeft: "1.25em" }}>
        {ids.map((id) => (
          <li key={id}>
            <Link
              component="button"
              type="button"
              onClick={() => {
                onSelect?.(id);
                setTarget(id);
              }}
            >
              {labels[id] ?? id}
            </Link>
          </li>
        ))}
      </ul>
    </Alert>
  );
}
