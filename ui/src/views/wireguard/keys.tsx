// The gear button the WireGuard volt moves into a key field's label: it fetches a key (a
// pair for an instance, a PSK for a peer) and fills the dialog's fields from the answer.
import SettingsIcon from "@mui/icons-material/Settings";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import IconButton from "@mui/material/IconButton";
import Stack from "@mui/material/Stack";
import Tooltip from "@mui/material/Tooltip";
import { useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { Field } from "../../forms/Field";
import type { FieldRenderer } from "../../forms/FormBody";
import { useTranslations } from "../../i18n";

/** A key field with the gear beside it: `endpoint`'s answer, when its status is `ok`,
 * fills each field of `fills` from the answer's key named beside it. */
export function generated(
  title: string,
  endpoint: string,
  fills: [field: string, key: string][],
): FieldRenderer {
  return (props) => (
    <Generated {...props} title={title} endpoint={endpoint} fills={fills} />
  );
}

function Generated({
  field,
  value,
  model,
  error,
  onChange,
  title,
  endpoint,
  fills,
}: Parameters<FieldRenderer>[0] & {
  title: string;
  endpoint: string;
  fills: [field: string, key: string][];
}) {
  const t = useTranslations();
  const [failure, setFailure] = useState<string>();
  const generate = async () => {
    setFailure(undefined);
    try {
      const answer = await call<Record<string, unknown>>("GET", endpoint);
      if (answer.status === "ok")
        for (const [id, key] of fills)
          onChange(id, typeof answer[key] === "string" ? answer[key] : "");
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    }
  };
  const label = t(title);
  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: "flex-start" }}>
      <Box sx={{ flexGrow: 1 }}>
        <Field
          field={field}
          value={value}
          options={model.options[field.id]}
          error={error}
          showHelp={false}
          onChange={(next) => onChange(field.id, next)}
        />
        {failure && <Alert severity="error">{failure}</Alert>}
      </Box>
      <Tooltip title={label}>
        <IconButton aria-label={label} onClick={() => void generate()}>
          <SettingsIcon />
        </IconButton>
      </Tooltip>
    </Stack>
  );
}
