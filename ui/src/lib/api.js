import { createContext, useContext } from "react";
// Thin client for the opn-api endpoints, plus a promise cache that lets
// components read with React 19 `use()` under <Suspense>.

const TOKEN = "opnsense-token";
const USER = "opnsense-user";

export const session = {
  token: () => safe(() => sessionStorage.getItem(TOKEN)) || "",
  user: () => safe(() => sessionStorage.getItem(USER)) || "",
  set(token, user) {
    safe(() => {
      sessionStorage.setItem(TOKEN, token);
      sessionStorage.setItem(USER, user);
    });
    emit();
  },
  clear() {
    safe(() => {
      sessionStorage.removeItem(TOKEN);
      sessionStorage.removeItem(USER);
    });
    cache.clear();
    emit();
  },
};

function safe(fn) {
  try {
    return fn();
  } catch {
    return undefined;
  }
}

const listeners = new Set();
function emit() {
  for (const listener of listeners) listener();
}
export function onSession(listener) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

async function request(url, { method = "GET", body, signal } = {}) {
  const headers = new Headers();
  const token = session.token();
  if (token) headers.set("authorization", `Bearer ${token}`);
  if (method !== "GET") headers.set("content-type", "application/json");
  const response = await fetch(url, {
    method,
    headers,
    body: method === "GET" ? undefined : JSON.stringify(body ?? {}),
    signal,
  });
  let data;
  try {
    data = await response.json();
  } catch {
    throw new Error(`${url} answered ${response.status} without JSON.`);
  }
  if (data?.status_msg === "authentication required") {
    session.clear();
  }
  return data;
}

// `signal` lets a page abort a long poll when it unmounts, as leaving a PHP page does.
export const getJson = (url, signal) => request(url, { signal });
export const postJson = (url, body) => request(url, { method: "POST", body });

// ---- Suspense cache ----
// Keys carry the page load that read them: opening a page reads its data afresh, as every
// PHP page load does, while the page being left keeps what it already has.
const cache = new Map();
let loads = 0;
export const PageLoad = createContext(0);
/** A new page load (Page.jsx, when the page changes); entries older than the last one go. */
export function nextPageLoad() {
  loads += 1;
  for (const key of [...cache.keys()]) {
    if (Number(key.split(" ", 1)[0]) < loads - 1) cache.delete(key);
  }
  return loads;
}

export function read(key, load) {
  if (!cache.has(key)) {
    const promise = load();
    cache.set(key, promise);
    promise.catch(() => cache.delete(key));
  }
  return cache.get(key);
}

export function readUrl(url, method = "GET", load = 0) {
  return read(`${load} ${method} ${url}`, () => (method === "POST" ? postJson(url, {}) : getJson(url)));
}

/** readUrl for the page load the calling component belongs to. */
export function useRead(url, method = "GET") {
  return readUrl(url, method, useContext(PageLoad));
}

export function invalidate(prefix = "") {
  for (const key of [...cache.keys()]) {
    if (key.includes(prefix)) cache.delete(key);
  }
}

export function failure(data, fallback = "The firewall refused the change.") {
  if (!data) return fallback;
  if (data.validations && Object.keys(data.validations).length) {
    return Object.entries(data.validations)
      .map(([field, message]) => `${field.split(".").pop()}: ${Array.isArray(message) ? message.join(" ") : message}`)
      .join(" ");
  }
  if (data.status_msg === "privilege denied") return "Your account can open this page but not change it.";
  const message = String(data.errorMessage || data.status_msg || data.message || "").trim();
  if (/Action not allowed or missing/.test(message)) return "configd on this firewall does not know the apply action (Action not allowed or missing).";
  return message || fallback;
}

export const saved = (data) => data?.result === "saved" || data?.result === "ok" || data?.status === "ok";
