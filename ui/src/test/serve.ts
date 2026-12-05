// A page's API as the stock GUI answered it: the installed forms and grids as recorded,
// each path's recorded case (its masked uuids made distinct), and the page's own answers.
import { recordedForm, recording, stubFetch, type Sent } from "./recorded";

let count = 0;
/** A recorded answer, its masked uuids made distinct again. */
export const distinct = (body: string) =>
  body.replace(
    /<uuid>/g,
    () => `00000000-0000-4000-8000-${String(++count).padStart(12, "0")}`,
  );

/** The recorded case named for each GET or POST path, a page's own answers first (a key
 * ending in `/*` answering every path under it). */
export function serveRecorded(
  recorded: Record<string, string>,
  own: Record<string, (sent: Sent) => string | Response> = {},
): Sent[] {
  return stubFetch((sent) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    const path = sent.url.replace(/[?].*$/, "").replace(/\/$/, "");
    for (const [prefix, answer] of Object.entries(own)) {
      // `…/*`: any path under it (a served row's uuid, made distinct when served).
      const matches = prefix.endsWith("/*")
        ? path.startsWith(prefix.slice(0, -1))
        : path === prefix;
      if (!matches) continue;
      const given = answer(sent);
      return typeof given === "string" ? ok(given) : given;
    }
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
