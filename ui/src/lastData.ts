// The last answer of every read, for the session, so a list can show its last data at once
// while it asks again. Every write empties it (`begin`, then again in `finish`), and a read
// answered after a write was sent is not kept: it may be older than the write.
//
// Callers must not mutate what `peek` returns: the same object is handed out each time.

type Method = "GET" | "POST";

/** At most this many answers are kept, the oldest dropped first. */
export const KEPT_MAX = 200;

const kept = new Map<string, unknown>();
let generation = 0;

function keyOf(method: Method, url: string, body?: unknown): string {
  return `${method} ${url} ${JSON.stringify(body ?? null)}`;
}

/** A GET, or a POST to a search endpoint: `search_jobs`, `searchItem`, `search_item/`. */
export function isRead(method: Method, url: string): boolean {
  if (method === "GET") return true;
  // The last segment, past a trailing slash: most grids' URLs end in one.
  const path = (url.split("?")[0] ?? "").replace(/\/+$/, "");
  return (path.split("/").pop() ?? "").startsWith("search");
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
  return { key: keyOf(method, url, body), read, generation };
}

/**
 * Note that a call ended. A write empties the store again and counts as a new generation,
 * however it ended: call this for it on every path that ends (a sign-in never settles, so
 * it does not run there, which is harmless: the page navigates to the login screen). A read
 * passes its answer only when it was ok, and it is kept only if no write was sent or ended
 * since `begin`: such a read may have been served before the write took effect.
 */
export function finish(started: Started, answer?: unknown): void {
  if (!started.read) {
    generation += 1;
    forgetAll();
    return;
  }
  if (answer === undefined || started.generation !== generation) return;
  kept.delete(started.key);
  kept.set(started.key, answer);
  if (kept.size > KEPT_MAX) {
    const oldest = kept.keys().next();
    if (!oldest.done) kept.delete(oldest.value);
  }
}
