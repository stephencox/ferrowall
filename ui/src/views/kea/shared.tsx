// What the Kea pages share: the service widget `updateServiceControlUI('kea')` puts in the
// header, a settings page's form with its Apply (save first, then `kea/service/reconfigure`),
// and the rule `manual_config` brings: every section but its own hidden.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import { useState } from "react";
import type { Shown } from "../../forms/FormBody";
import { ModelForm } from "../../forms/ModelForm";
import { useForm } from "../../forms/useForm";
import { ServiceControl } from "../../service/ServiceControl";

export const RECONFIGURE = "/api/kea/service/reconfigure";

export function KeaService({ refresh = 0 }: { refresh?: number }) {
  return (
    <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
      <ServiceControl service="kea" refresh={refresh} />
    </Stack>
  );
}

/** With `<prefix>.general.manual_config` on, only the section holding it shows. */
export function manualConfig(prefix: string): Shown {
  const field = `${prefix}.general.manual_config`;
  return (item, values) => {
    if (!("children" in item) || values[field] !== true) return true;
    return item.children.some((child) => child.id === field);
  };
}

/** A settings page: its form over `<api>get` and `<api>set`, and Apply. */
export function KeaSettingsPage({
  form: name,
  api,
  shown,
}: {
  form: string;
  api: string;
  shown?: Shown;
}) {
  const form = useForm("OPNsense", "Kea", name);
  const [applied, setApplied] = useState(0);
  if (form instanceof Error)
    return <Alert severity="error">{form.message}</Alert>;
  if (!form) return <LinearProgress />;
  return (
    <Stack spacing={2}>
      <KeaService refresh={applied} />
      <ModelForm
        form={form}
        get={`${api}get`}
        set={`${api}set`}
        apply={RECONFIGURE}
        shown={shown}
        onApplied={() => setApplied((count) => count + 1)}
      />
    </Stack>
  );
}
