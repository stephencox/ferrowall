// What the Unbound settings pages share: the service widget over each, and a settings
// form whose Apply saves it first (base_apply_button.volt's onPreAction), then posts the
// page's reconfigure and signals the widget.
import Stack from "@mui/material/Stack";
import { useState } from "react";
import type { Shown } from "../../forms/FormBody";
import { ModelForm } from "../../forms/ModelForm";
import type { FormDefinition } from "../../forms/types";
import { ServiceControl } from "../../service/ServiceControl";

export const SETTINGS = "/api/unbound/settings/";

/** The service widget, as `updateServiceControlUI('unbound')` puts it in the header. */
export function UnboundService({ refresh = 0 }: { refresh?: number }) {
  return (
    <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
      <ServiceControl service="unbound" refresh={refresh} />
    </Stack>
  );
}

export function UnboundForm({
  form,
  apply,
  shown,
}: {
  form: FormDefinition;
  apply: string;
  shown?: Shown;
}) {
  const [applied, setApplied] = useState(0);
  return (
    <Stack spacing={2}>
      <UnboundService refresh={applied} />
      <ModelForm
        form={form}
        get={`${SETTINGS}get`}
        set={`${SETTINGS}set`}
        apply={apply}
        shown={shown}
        onApplied={() => setApplied((count) => count + 1)}
      />
    </Stack>
  );
}
