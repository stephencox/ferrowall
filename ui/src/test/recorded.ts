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

const forms = import.meta.glob<Record<string, { form: string; grid: string }>>(
  "../../../crates/ferrowall-api/testdata/goldens/forms.php.json",
  { eager: true, import: "default" },
);

/** An installed form as the server's /ferrowall/forms gives it: getForm() on 26.7. */
export function recordedForm(
  name: string,
  part: "form" | "grid" = "form",
): unknown {
  const recorded = Object.values(forms)[0]?.[name];
  if (!recorded) throw new Error(`no form ${name}`);
  return JSON.parse(recorded[part]) as unknown;
}

const cases = import.meta.glob<{ name: string; body?: string }[]>(
  "../../../crates/ferrowall-api/testdata/http/cases.json",
  { eager: true, import: "default" },
);

/** The body a recorded case sent the stock GUI. */
export function sentBody(name: string): string {
  const found = Object.values(cases)[0]?.find((entry) => entry.name === name);
  if (found?.body === undefined) throw new Error(`no case ${name} with a body`);
  return found.body;
}

// The peer's answers; the no-peer ones are configd's plain text as often as JSON.
const ha = import.meta.glob<unknown>(
  [
    "../../../crates/ferrowall-api/testdata/ha/peer-*.json",
    "../../../crates/ferrowall-api/testdata/ha/unreachable-*.json",
  ],
  { eager: true, import: "default" },
);

/** configd's answer about the HA peer, as recorded (testdata/ha). */
export function haRecording(name: string): unknown {
  const found = ha[`../../../crates/ferrowall-api/testdata/ha/${name}.json`];
  if (found === undefined) throw new Error(`no ha recording ${name}`);
  return found;
}

const diagnostics = import.meta.glob<{
  cases: { case: { action: string }; answer: unknown }[];
}>("../../../crates/ferrowall-api/testdata/diagnostics/golden.json", {
  eager: true,
  import: "default",
});

/** PHP's answer to a diagnostics action, from the golden run on the VM. */
export function diagnosticsAnswer(action: string): unknown {
  const golden = Object.values(diagnostics)[0];
  const found = golden?.cases.find((entry) => entry.case.action === action);
  if (!found) throw new Error(`no golden answer for ${action}`);
  return found.answer;
}

const firmware = import.meta.glob<
  { case: { name: string }; answer: unknown }[]
>("../../../crates/ferrowall-api/testdata/firmware/golden.json", {
  eager: true,
  import: "default",
});

/** PHP's answer to a firmware case, by its name, from the golden run on the VM. */
export function firmwareAnswer(name: string): unknown {
  const golden = Object.values(firmware)[0];
  const found = golden?.find((entry) => entry.case.name === name);
  if (!found) throw new Error(`no firmware answer for ${name}`);
  return found.answer;
}

/** A legacy page's recorded save (tools/goldens/legacy.sh): what the stock form posted. */
export interface LegacyRecording {
  posted: [string, string][];
  input_errors: string[];
}

const legacyPrefix = "../../../crates/ferrowall-api/testdata/legacy/";
const legacyRecordings = import.meta.glob<LegacyRecording>(
  "../../../crates/ferrowall-api/testdata/legacy/*.json",
  { eager: true, import: "default" },
);

export function legacyRecording(name: string): LegacyRecording {
  const found = legacyRecordings[`${legacyPrefix}${name}.json`];
  if (!found) throw new Error(`no legacy recording ${name}`);
  return found;
}

/** A recorded form as PHP reads it into `$_POST`: `name[]` fields as lists. */
export function postedForm(
  pairs: [string, string][],
): Record<string, string | string[]> {
  const form: Record<string, string | string[]> = {};
  for (const [name, value] of pairs) {
    if (name.endsWith("[]")) {
      const key = name.slice(0, -2);
      const list = form[key];
      form[key] = Array.isArray(list) ? [...list, value] : [value];
    } else {
      form[name] = value;
    }
  }
  return form;
}
