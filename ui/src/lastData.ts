// The last answer of every POST read (a search, or one of `READ_POSTS`) and of the GETs in
// `READ_GETS`, for the session, so a page can show its last data at once while it asks again.
// Any other GET is a read too, so it empties nothing, but its answer is never kept: GETs carry
// the translations catalogue, config diffs and generated keys and OTP seeds, which have no
// business sitting in memory. Every write empties the store (`begin`, then again in
// `finish`), and a read answered after a write was sent is not kept: it may be older than
// the write.
//
// Callers must not mutate what `peek` returns: the same object is handed out each time.

import readGets from "./readGets.json";
import readPosts from "./readPosts.json";

type Method = "GET" | "POST";

/** At most this many answers are kept, the oldest dropped first. */
export const KEPT_MAX = 200;

const kept = new Map<string, unknown>();
let generation = 0;

function keyOf(method: Method, url: string, body?: unknown): string {
  return `${method} ${url} ${JSON.stringify(body ?? null)}`;
}

/**
 * The POSTs that only read, besides the searches: those a page sends without being asked
 * (on load or on a poll), each checked in OPNsense's controller. Exact paths, where `*` is
 * one segment of any name. A read left off costs only kept data; a write put on would let a
 * list show what it was before a save, so nothing goes on unchecked. The list is
 * `readPosts.json`, which maps each path to why it is a read; the parity tool and the server
 * read the same file.
 */
export const READ_POSTS: readonly string[] = Object.keys(readPosts);

/**
 * The GETs whose answer is kept, by exact path (no query, no trailing slash): each a page
 * that is slow to answer and carries no secret (firmware info, the firewall live log, the
 * firewall statistics). The list is `readGets.json`, which maps each path to what answers it.
 * A query is part of the key, so each answer is its own (a statistics tab's, a log's limit).
 */
export const READ_GETS: readonly string[] = Object.keys(readGets);

/** A GET in `READ_GETS`, unless it asks for the log after a point (a non-empty `digest`, the
 * live log's poll): those few rows are not the page, and kept they would hide its seed. */
function keptGet(url: string): boolean {
  const [path = "", query = ""] = url.split("?");
  return (
    READ_GETS.includes(path.replace(/\/+$/, "")) &&
    !new URLSearchParams(query).get("digest")
  );
}

/** Whether `path` is `pattern`, segment by segment, `*` matching any one segment. */
function matches(pattern: string, path: string): boolean {
  const want = pattern.split("/");
  const have = path.split("/");
  return (
    want.length === have.length &&
    want.every((part, at) => part === "*" || part === have[at])
  );
}

/** A GET, a POST to a search endpoint (`search_jobs`, `searchItem`, `search_item/`), or one
 * of `READ_POSTS`. */
export function isRead(method: Method, url: string): boolean {
  if (method === "GET") return true;
  // Past a trailing slash: most grids' URLs end in one.
  const path = (url.split("?")[0] ?? "").replace(/\/+$/, "");
  if ((path.split("/").pop() ?? "").startsWith("search")) return true;
  return READ_POSTS.some((pattern) => matches(pattern, path));
}

/** The last kept answer for exactly this method, URL and body. */
export function peek<T>(
  method: Method,
  url: string,
  body?: unknown,
): T | undefined {
  return kept.get(keyOf(method, url, body)) as T | undefined;
}

export function forgetAll(): void {
  kept.clear();
}

/** A call under way: what `begin` gives and `finish` takes. */
export interface Started {
  readonly key: string;
  readonly read: boolean;
  /** A POST read, or a GET in `READ_GETS`: its answer is kept. */
  readonly keep: boolean;
  readonly generation: number;
}

/** Note that a call is sent. A write empties the store now; `forceWrite` makes any call one. */
export function begin(
  method: Method,
  url: string,
  body?: unknown,
  forceWrite = false,
): Started {
  const read = !forceWrite && isRead(method, url);
  if (!read) {
    generation += 1;
    forgetAll();
  }
  return {
    key: keyOf(method, url, body),
    read,
    keep: read && (method === "POST" || keptGet(url)),
    generation,
  };
}

/**
 * Note that a call ended. A write empties the store again and counts as a new generation,
 * however it ended: call this for it on every path that ends (a sign-in never settles, so
 * it does not run there, which is harmless: the page navigates to the login screen). A read
 * passes its answer only when it was ok, and a POST read's is kept only if no write was sent
 * or ended since `begin`: such a read may have been served before the write took effect. A
 * GET's answer is kept only if it is in `READ_GETS`.
 */
export function finish(started: Started, answer?: unknown): void {
  if (!started.read) {
    generation += 1;
    forgetAll();
    return;
  }
  if (
    !started.keep ||
    answer === undefined ||
    started.generation !== generation
  )
    return;
  kept.delete(started.key);
  kept.set(started.key, answer);
  if (kept.size > KEPT_MAX) {
    const oldest = kept.keys().next();
    if (!oldest.done) kept.delete(oldest.value);
  }
}
