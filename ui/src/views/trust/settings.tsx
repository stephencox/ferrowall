// views/OPNsense/Trust/settings.volt: System: Trust: Settings, the `settings` form over the
// `Trust\General` model; the configuration constraints show while they are enabled, and
// Apply saves the form, then `trust/settings/reconfigure`.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import type { Shown } from "../../forms/FormBody";
import { ModelForm } from "../../forms/ModelForm";
import { useForm } from "../../forms/useForm";

/** `$(".config_constraints").closest('tr')`: shown only while the constraints are enabled. */
const constraints: Shown = (field, values) => {
  const classes = typeof field.style === "string" ? field.style.split(" ") : [];
  if (!classes.includes("config_constraints")) return true;
  const enabled = values["trust.enable_config_constraints"];
  return enabled === true || enabled === "1";
};

export function TrustSettings() {
  const form = useForm("OPNsense", "Trust", "settings");
  if (!form) return <LinearProgress />;
  if (form instanceof Error)
    return <Alert severity="error">{form.message}</Alert>;
  return (
    <ModelForm
      form={form}
      get="/api/trust/settings/get"
      set="/api/trust/settings/set"
      apply="/api/trust/settings/reconfigure"
      shown={constraints}
    />
  );
}
