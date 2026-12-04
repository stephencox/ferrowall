// views/OPNsense/Unbound/general.volt: Services: Unbound DNS: General. The general form
// (`settings/get`); Apply saves it, then `service/reconfigure_general` (DNS reload, the
// service's reconfigure, the DHCP restart), and signals the service widget.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import { UnboundForm } from "./shared";
import { useForm } from "../../forms/useForm";

export function UnboundGeneral() {
  const form = useForm("OPNsense", "Unbound", "general");
  if (form instanceof Error)
    return <Alert severity="error">{form.message}</Alert>;
  if (!form) return <LinearProgress />;
  return (
    <UnboundForm form={form} apply="/api/unbound/service/reconfigure_general" />
  );
}
