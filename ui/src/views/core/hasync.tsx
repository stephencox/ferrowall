// views/OPNsense/Core/hasync.volt: the `hasyncSettings` form, Apply saving it first, then
// `core/hasync/reconfigure`.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import { ModelForm } from "../../forms/ModelForm";
import { useForm } from "../../forms/useForm";

export function CoreHasync() {
  const form = useForm("OPNsense", "Core", "hasyncSettings");
  if (!form) return <LinearProgress />;
  if (form instanceof Error)
    return <Alert severity="error">{form.message}</Alert>;
  return (
    <ModelForm
      form={form}
      get="/api/core/hasync/get"
      set="/api/core/hasync/set"
      apply="/api/core/hasync/reconfigure"
    />
  );
}
