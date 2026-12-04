// views/OPNsense/Unbound/acl.volt: Services: Unbound DNS: Access Lists. The default action
// (the acl form, saved as soon as it changes), the "Access Control Lists" grid over
// dialogAcl, and Apply (`service/reconfigure`).
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { useEffect, useRef, useState } from "react";
import { useModelForm } from "../../forms/ModelForm";
import type { FormDefinition } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { SETTINGS, UnboundService } from "./shared";

/** A settings form saved on each change the user makes (the volt's change handler). */
export function SavedOnChange({ form }: { form: FormDefinition }) {
  const settings = useModelForm(form, `${SETTINGS}get`, `${SETTINGS}set`);
  // The latest save, so a change saves what the form holds then.
  const save = useRef(settings.save);
  useEffect(() => {
    save.current = settings.save;
  });
  const { changes } = settings;
  useEffect(() => {
    if (changes > 0) void save.current();
  }, [changes]);
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={3}>{settings.body}</Stack>
    </Paper>
  );
}

export function UnboundAcl() {
  const t = useTranslations();
  const form = useForm("OPNsense", "Unbound", "acl");
  const dialog = useForm("OPNsense", "Unbound", "dialogAcl");
  const grid = useFormGrid("OPNsense", "Unbound", "dialogAcl", "dialogAcl");
  const [applied, setApplied] = useState(0);
  const failed = [form, dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (
    !form ||
    !dialog ||
    !grid ||
    form instanceof Error ||
    dialog instanceof Error ||
    grid instanceof Error
  )
    return <LinearProgress />;
  return (
    <Stack spacing={2}>
      <UnboundService refresh={applied} />
      <SavedOnChange form={form} />
      <ModelGrid
        grid={grid}
        dialog={dialog}
        title={t("Edit ACL")}
        apply="/api/unbound/service/reconfigure"
        onApplied={() => setApplied((count) => count + 1)}
        actions={
          <Typography sx={{ fontWeight: 800, fontStyle: "italic" }}>
            {t("Access Control Lists")}
          </Typography>
        }
        endpoints={{
          search: `${SETTINGS}search_acl`,
          get: `${SETTINGS}get_acl/`,
          set: `${SETTINGS}set_acl/`,
          add: `${SETTINGS}add_acl/`,
          del: `${SETTINGS}del_acl/`,
          toggle: `${SETTINGS}toggle_acl/`,
        }}
      />
    </Stack>
  );
}
