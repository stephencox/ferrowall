// views/OPNsense/Unbound/advanced.volt: Services: Unbound DNS: Advanced. The advanced form
// (`settings/get`), the serve-expired options shown only while Serve Expired Responses is
// on; Apply saves it, then `service/reconfigure`.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import type { Shown } from "../../forms/FormBody";
import { useForm } from "../../forms/useForm";
import { UnboundForm } from "./shared";

/** `row_toggle()`: a `serveexpired_child` row shows while the parent is checked. */
const byParent: Shown = (field, values) => {
  const style =
    "style" in field && typeof field.style === "string" ? field.style : "";
  if (!style.split(" ").includes("serveexpired_child")) return true;
  const parent = values["unbound.advanced.serveexpired"];
  return parent === true || parent === "1";
};

export function UnboundAdvanced() {
  const form = useForm("OPNsense", "Unbound", "advanced");
  if (form instanceof Error)
    return <Alert severity="error">{form.message}</Alert>;
  if (!form) return <LinearProgress />;
  return (
    <UnboundForm
      form={form}
      apply="/api/unbound/service/reconfigure"
      shown={byParent}
    />
  );
}
