// What the Trust pages' scripts share: the `.action` rows shown for the chosen method, the
// issuer whose subject fills the form, the certificate info dialog, and `download_content()`.
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import { useId } from "react";
import { call } from "../../api";
import { Field } from "../../forms/Field";
import type { FieldRenderer, Opened, Shown } from "../../forms/FormBody";
import type { FieldValue } from "../../forms/types";
import { useTranslations } from "../../i18n";
import { usePhone } from "../../phone";

/** A dropdown's chosen key. */
export function chosen(value: FieldValue | undefined): string {
  const first = Array.isArray(value) ? value[0] : value;
  return typeof first === "string" ? first : "";
}

/** `$(".action")`: a row or section with the `action` class (or `name`) shows for its
 * methods only. */
export function byAction(methodField: string, name = "action"): Shown {
  return (field, values) => {
    const classes =
      typeof field.style === "string" ? field.style.split(" ") : [];
    if (!classes.includes(name)) return true;
    return classes.includes(`${name}_${chosen(values[methodField])}`);
  };
}

/** The views' script on the method's change: the PEM section (`pem_section`) opened for
 * the methods that paste PEM data, closed for the others. */
export function pemOpened(methodField: string, pasting: string[]): Opened {
  return (section, values) => {
    const classes =
      typeof section.style === "string" ? section.style.split(" ") : [];
    if (!classes.includes("pem_section")) return undefined;
    return pasting.includes(chosen(values[methodField]));
  };
}

/** `download_content()`: `content` saved by the browser as `name`; base64 when `binary`. */
export function download(content: string, name: string, binary = false) {
  const data = binary
    ? Uint8Array.from(atob(content), (c) => c.charCodeAt(0))
    : content;
  const link = document.createElement("a");
  link.href = URL.createObjectURL(
    new Blob([data], { type: "application/octet-stream" }),
  );
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}

/** `ca_info`'s fields the views copy into the form. */
const COPIED = [
  "city",
  "state",
  "country",
  "name",
  "email",
  "organization",
  "ocsp_uri",
];

/** The issuer, with the view's change handler: the chosen CA's subject fills the form
 * (`prefix` the form's model, `api` the controller's); `clear` empties those fields when the
 * CA answers nothing, as cert.volt does. */
export function issuer(
  api: string,
  prefix: string,
  clear: boolean,
): FieldRenderer {
  return ({ field, value, model, onChange }) => {
    return (
      <Field
        field={field}
        value={value}
        options={model.options[field.id]}
        placeholder={model.placeholders[field.id]}
        showHelp={false}
        onChange={(next) => {
          onChange(field.id, next);
          call<Record<string, unknown>>(
            "GET",
            `${api}ca_info/${chosen(next)}`,
          ).then(
            (info) => {
              for (const name of COPIED) {
                const found = info[name];
                if (info.name === undefined) {
                  if (clear) onChange(`${prefix}.${name}`, "");
                } else if (typeof found === "string" && found !== "") {
                  onChange(`${prefix}.${name}`, found);
                }
              }
            },
            () => undefined,
          );
        }}
      />
    );
  };
}

/** The method, offering only the methods the view leaves enabled on opening this item
 * (`offered` reads the item as loaded). */
export function method(
  offered: (values: Record<string, FieldValue>) => string[] | undefined,
): FieldRenderer {
  return ({ field, value, model, onChange }) => {
    const allowed = offered(model.values);
    const options = model.options[field.id];
    return (
      <Field
        field={field}
        value={value}
        options={
          allowed
            ? options?.filter((option) => allowed.includes(option.value))
            : options
        }
        placeholder={model.placeholders[field.id]}
        showHelp={false}
        onChange={(next) => onChange(field.id, next)}
      />
    );
  };
}

/** "Certificate info": `raw_dump`'s output as the view shows it. */
export function InfoDialog({
  text,
  onClose,
}: {
  text: string;
  onClose: () => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  const id = useId();
  return (
    <Dialog
      fullScreen={phone}
      open
      onClose={onClose}
      maxWidth="lg"
      aria-labelledby={id}
    >
      <DialogTitle id={id}>{t("Certificate info")}</DialogTitle>
      <DialogContent>
        <Box
          component="pre"
          sx={{ fontFamily: "monospace", whiteSpace: "pre", m: 0 }}
        >
          {text}
        </Box>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t("Close")}</Button>
      </DialogActions>
    </Dialog>
  );
}
