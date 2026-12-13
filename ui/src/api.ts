// Calls to ferrowall's API, as opnsense.js's ajaxCall() and friends make them to the stock
// one: JSON both ways, the page's CSRF token on writes, and the login page when signed out.

import { begin, finish } from "./lastData";

/** An answer with an error status, and its body. */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly body: unknown,
  ) {
    super(`HTTP ${status}`);
    this.name = "ApiError";
  }
}

/** The browser's navigation, kept apart so tests can watch it. */
export const browser = {
  assign(url: string) {
    window.location.assign(url);
  },
  open(url: string) {
    window.open(url, "_blank", "noopener");
  },
};

/** The token the server put into the page, as the stock layout puts it into its JS. */
function csrfToken(): string {
  return (
    document.querySelector<HTMLMetaElement>('meta[name="csrf-token"]')
      ?.content ?? ""
  );
}

/**
 * The login page, coming back to this page afterwards: doAuth()'s `/?url=` round trip.
 * Nothing that waits on the call should go on, so the promise never settles.
 */
function signIn(): Promise<never> {
  const { pathname, search, hash } = window.location;
  browser.assign(`/?url=${encodeURIComponent(pathname + search + hash)}`);
  return new Promise<never>(() => {});
}

function parse(text: string): unknown {
  if (!text) return null;
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return text;
  }
}

/**
 * A call to the API. A POST read's answer (a search's, or one of `READ_POSTS`) is kept under
 * `keyBody` with its method and URL: the body sent, unless the caller files it under another
 * that names the same answer each time (a search whose body carries the time it was sent).
 * A GET's answer is kept only if it is one of `READ_GETS`.
 */
export async function call<T>(
  method: "GET" | "POST",
  url: string,
  body?: unknown,
  keyBody: unknown = body,
): Promise<T> {
  const started = begin(method, url, keyBody);
  let value: T | undefined;
  try {
    value = await send<T>(method, url, body);
    return value;
  } finally {
    finish(started, value);
  }
}

async function send<T>(
  method: "GET" | "POST",
  url: string,
  body?: unknown,
): Promise<T> {
  const headers: Record<string, string> = { Accept: "application/json" };
  if (method === "POST") {
    headers["Content-Type"] = "application/json";
    headers["X-CSRFToken"] = csrfToken();
  }
  const response = await fetch(url, {
    method,
    headers,
    body: method === "POST" ? JSON.stringify(body ?? {}) : undefined,
    credentials: "same-origin",
    redirect: "manual",
  });
  if (response.status === 401) return signIn();
  // doAuth() redirects both a signed-out call and one the ACL refuses; only the shell's
  // own endpoint, which needs nothing but a session, tells them apart.
  if (response.type === "opaqueredirect") {
    const shell = await fetch("/ferrowall/shell", {
      credentials: "same-origin",
      redirect: "manual",
    });
    if (shell.status === 401 || shell.type === "opaqueredirect")
      return signIn();
    throw new ApiError(403, null);
  }
  const value = parse(await response.text());
  if (!response.ok) throw new ApiError(response.status, value);
  return value as T;
}

/**
 * A legacy endpoint a stock page's script asks with jQuery (`getserviceproviders.php`):
 * a GET, or a form POST with the CSRF token; its answer as text.
 */
export async function form(
  url: string,
  fields?: Record<string, string>,
): Promise<string> {
  const started = begin(
    fields ? "POST" : "GET",
    url,
    fields,
    fields !== undefined,
  );
  let text: string | undefined;
  try {
    text = await sendForm(url, fields);
    return text;
  } finally {
    finish(started, text);
  }
}

async function sendForm(
  url: string,
  fields?: Record<string, string>,
): Promise<string> {
  const response = await fetch(url, {
    method: fields ? "POST" : "GET",
    headers: fields
      ? {
          "Content-Type": "application/x-www-form-urlencoded",
          "X-CSRFToken": csrfToken(),
        }
      : {},
    body: fields ? new URLSearchParams(fields).toString() : undefined,
    credentials: "same-origin",
    redirect: "manual",
  });
  if (response.status === 401) return signIn();
  const text = await response.text();
  if (!response.ok) throw new ApiError(response.status, text);
  return text;
}
