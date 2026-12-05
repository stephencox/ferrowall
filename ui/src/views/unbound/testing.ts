// The Unbound pages' tests: the forms and grids as recorded, the Task 2 recordings, and
// each page's own posts answered as the stock API answers them.
import type { Sent } from "../../test/recorded";
import { serveRecorded } from "../../test/serve";

export { distinct, posted } from "../../test/serve";

/** The recorded answer for each GET or POST path, a page's own answers first. */
export function serveUnbound(
  own: Record<string, (sent: Sent) => string> = {},
): Sent[] {
  return serveRecorded(
    {
      "/api/unbound/settings/get": "unbound_settings_model_get",
      "/api/unbound/settings/search_host_override":
        "unbound_settings_host_search",
      "/api/unbound/settings/searchDot": "unbound_settings_dot_search",
      "/api/unbound/settings/searchForward": "unbound_settings_forward_search",
      "/api/unbound/settings/getDot": "unbound_settings_dot_get_new",
      "/api/unbound/settings/searchDnsbl": "unbound_settings_dnsbl_search",
      "/api/unbound/settings/search_acl": "unbound_settings_acl_search",
      "/api/unbound/settings/get_nameservers": "unbound_settings_nameservers",
      "/api/unbound/service/status": "unbound_service_status",
    },
    own,
  );
}
