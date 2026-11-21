// A save that was kept but whose backend steps (a configd action, a helper step) failed: the
// steps by name, as the System pages show them, so an Apply can be tried again knowingly.
import Alert from "@mui/material/Alert";

export function FailedSteps({ steps }: { steps?: string[] }) {
  if (!steps?.length) return null;
  return <Alert severity="warning">{steps.join(", ")}</Alert>;
}
