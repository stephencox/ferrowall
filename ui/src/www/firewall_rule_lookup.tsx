// www/firewall_rule_lookup.php: a log line's rule id, opened in a window of its own, goes to
// the page its rule is edited on (the address the stock page redirects to), or the window
// closes, as the stock page's script closes it, when there is none.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import { useEffect, useState } from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { navigate } from "../navigation";

const PAGE = "/ferrowall/www/firewall_rule_lookup.php";

export function FirewallRuleLookup() {
  const [failure, setFailure] = useState<string>();
  useEffect(() => {
    call<{ location: string | null }>(
      "GET",
      `${PAGE}${window.location.search}`,
    ).then(
      (found) => {
        if (found.location) navigate(found.location);
        else window.close();
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);
  return failure ? (
    <Alert severity="error">{failure}</Alert>
  ) : (
    <LinearProgress />
  );
}
