// The read-only guard: which requests only read, and a page hook that aborts every other one,
// so a timing run on a real gateway can send nothing but reads. The list of read POSTs is
// `ui/src/readPosts.json`, the one the UI and the server use; the rule is `isRead` in
// `ui/src/lastData.ts`.
import { readFileSync } from "node:fs";

const FILE = new URL("../../../ui/src/readPosts.json", import.meta.url);

/** The exact paths of the POSTs that only read; `*` is one segment of any name. */
export const readPostPaths = Object.keys(
  JSON.parse(readFileSync(FILE, "utf8")),
);

/** Whether `path` is `pattern`, segment by segment, `*` matching any one segment. */
function matches(pattern, path) {
  const want = pattern.split("/");
  const have = path.split("/");
  return (
    want.length === have.length &&
    want.every((part, at) => part === "*" || part === have[at])
  );
}

/** The path of a URL or path, without its origin, query or trailing slashes. */
function pathOf(url) {
  const bare = url.split("?")[0] ?? "";
  const path = bare.replace(/^[a-z][a-z0-9+.-]*:\/\/[^/]*/i, "");
  return path.replace(/\/+$/, "");
}

/**
 * A GET or HEAD, a POST to a search endpoint (a last segment starting `search`), or a POST
 * to one of `readPostPaths`. Any `.php` POST is not a read.
 */
export function isReadRequest(method, url) {
  const verb = method.toUpperCase();
  if (verb === "GET" || verb === "HEAD") return true;
  if (verb !== "POST") return false;
  const path = pathOf(url);
  if (path.endsWith(".php")) return false;
  if ((path.split("/").pop() ?? "").startsWith("search")) return true;
  return readPostPaths.some((pattern) => matches(pattern, path));
}

/**
 * Routes every request of `page`: a read goes on, anything else is aborted and its
 * `METHOD path` pushed to `blocked`.
 */
export function guardReads(page) {
  const blocked = [];
  page.route("**/*", async (route) => {
    const request = route.request();
    if (isReadRequest(request.method(), request.url())) {
      await route.continue();
      return;
    }
    blocked.push(`${request.method()} ${pathOf(request.url())}`);
    await route.abort("blockedbyclient");
  });
  return { blocked };
}
