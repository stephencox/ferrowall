// The update guard's banner: on a page whose OPNsense files changed since ferrowall's
// verified version, the server refuses its writes; the banner says why and links to the same
// page in the PHP GUI, where the change can be made.
import Alert from "@mui/material/Alert";
import Link from "@mui/material/Link";
import { phpGuiUrl } from "../navigation";
import type { ShellFacts } from "./types";

export function GuardBanner({
  facts,
  path,
}: {
  facts: ShellFacts;
  /** The page shown, with its query and tab (they don't count). */
  path: string;
}) {
  const guard = facts.guard;
  const page = path.split(/[?#]/)[0] ?? "";
  if (!guard?.readonly.includes(page)) return null;
  return (
    <Alert severity="warning" sx={{ mb: 2 }}>
      {guard.message}{" "}
      <Link
        href={phpGuiUrl(path, facts)}
        target="_blank"
        rel="noopener noreferrer"
      >
        Open this page in the OPNsense GUI
      </Link>
    </Alert>
  );
}
