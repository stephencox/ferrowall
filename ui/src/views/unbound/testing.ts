// The Unbound pages' tests: the forms and grids as recorded, the Task 2 recordings, and
// each page's own posts answered as the stock API answers them.
import {
  recordedForm,
  recording,
  stubFetch,
  type Sent,
} from "../../test/recorded";

let count = 0;
/** A recorded answer, its masked uuids made distinct again. */
export const distinct = (body: string) =>
  body.replace(
    /<uuid>/g,
    () => `00000000-0000-4000-8000-${String(++count).padStart(12, "0")}`,
  );

/** The recorded answer for each GET or POST path, a page's own answers first. */
export function serveUnbound(
  own: Record<string, (sent: Sent) => string> = {},
): Sent[] {
  const recorded: Record<string, string> = {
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
  };
  return stubFetch((sent) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    const path = sent.url.replace(/[?].*$/, "").replace(/\/$/, "");
    for (const [prefix, answer] of Object.entries(own))
      if (path === prefix) return ok(answer(sent));
    const grid = /^\/ferrowall\/forms\/(.+)\/grid\/.+$/.exec(path);
    if (grid?.[1]) return ok(JSON.stringify(recordedForm(grid[1], "grid")));
    const form = /^\/ferrowall\/forms\/(.+)$/.exec(path);
    if (form?.[1]) return ok(JSON.stringify(recordedForm(form[1])));
    const name = recorded[path];
    if (name) return ok(distinct(recording(name).body));
    return new Response("", { status: 404 });
  });
}

/** The posts sent to `path`. */
export const posted = (sent: Sent[], path: string) =>
  sent.filter(
    ({ url, method }) =>
      method === "POST" &&
      url.replace(/[?].*$/, "").replace(/\/$/, "") === path,
  );
