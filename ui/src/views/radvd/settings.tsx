// views/OPNsense/Radvd/settings.volt: Services: Router Advertisements. The entries grid over
// dialogEntry, Apply (`service/reconfigure`, refreshing the service widget) and the
// service widget `updateServiceControlUI('radvd')` puts in the header.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import { useState } from "react";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";

const SETTINGS = "/api/radvd/settings/";

export function RadvdSettings() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Radvd", "dialogEntry");
  const grid = useFormGrid("OPNsense", "Radvd", "dialogEntry", "dialogEntry");
  const [applied, setApplied] = useState(0);
  if (dialog instanceof Error)
    return <Alert severity="error">{dialog.message}</Alert>;
  if (grid instanceof Error)
    return <Alert severity="error">{grid.message}</Alert>;
  if (!dialog || !grid) return <LinearProgress />;
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="radvd" refresh={applied} />
      </Stack>
      <ModelGrid
        grid={grid}
        dialog={dialog}
        title={t("Edit Entry")}
        apply="/api/radvd/service/reconfigure"
        onApplied={() => setApplied((count) => count + 1)}
        endpoints={{
          search: `${SETTINGS}search_entry/`,
          get: `${SETTINGS}get_entry/`,
          set: `${SETTINGS}set_entry/`,
          add: `${SETTINGS}add_entry/`,
          del: `${SETTINGS}del_entry/`,
          toggle: `${SETTINGS}toggle_entry/`,
        }}
      />
    </Stack>
  );
}
