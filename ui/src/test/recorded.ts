// The stock GUI's recorded answers (tools/goldens/http.sh), which the UI is tested against:
// the same files the server's tests replay.
import { vi } from "vitest";

export interface Recording {
  status: number;
  content_type: string | null;
  location: string | null;
  cookies: string[];
  body: string;
}

const prefix = "../../../crates/ferrowall-api/testdata/http/";
const recordings = import.meta.glob<Recording>(
  "../../../crates/ferrowall-api/testdata/http/*.json",
  { eager: true, import: "default" },
);

export function recording(name: string): Recording {
  const found = recordings[`${prefix}${name}.json`];
  if (!found) throw new Error(`no recording ${name}`);
  return found;
}

/** The recording as a fetch() answer. */
export function answer(name: string): Response {
  const { status, content_type, body } = recording(name);
  const headers: Record<string, string> = content_type
    ? { "content-type": content_type }
    : {};
  return new Response(body, { status, headers });
}

/** What fetch() gives for a redirect with `redirect: "manual"`. */
export function opaqueRedirect(): Response {
  const response = new Response(null, { status: 200 });
  Object.defineProperty(response, "type", { value: "opaqueredirect" });
  Object.defineProperty(response, "status", { value: 0 });
  return response;
}

export interface Sent {
  url: string;
  method: string;
  headers: Headers;
  body: string | undefined;
}

/** Stubs fetch() with `reply`, recording what was sent. */
export function stubFetch(reply: (sent: Sent) => Response): Sent[] {
  const sent: Sent[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn((url: string, init: RequestInit = {}) => {
      const request: Sent = {
        url,
        method: init.method ?? "GET",
        headers: new Headers(init.headers),
        body: typeof init.body === "string" ? init.body : undefined,
      };
      sent.push(request);
      return Promise.resolve(reply(request));
    }),
  );
  return sent;
}
