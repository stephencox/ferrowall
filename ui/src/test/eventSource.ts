// A browser EventSource for tests: each stream made is kept in `instances`, opened, fed
// messages and failed by the test as the server would.
import { vi } from "vitest";

export class FakeEventSource {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSED = 2;
  static instances: FakeEventSource[] = [];

  readyState = FakeEventSource.CONNECTING;
  closed = false;
  onopen: ((event: Event) => void) | null = null;
  onmessage: ((event: MessageEvent) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  readonly listeners: Record<string, Array<(event: MessageEvent) => void>> = {};

  constructor(readonly url: string) {
    FakeEventSource.instances.push(this);
  }

  addEventListener(type: string, listener: (event: MessageEvent) => void) {
    this.listeners[type] ??= [];
    this.listeners[type].push(listener);
  }

  /** A named event (`event: <type>`), its data as sent. */
  emit(type: string, data: string) {
    if (this.closed) return;
    for (const listener of this.listeners[type] ?? [])
      listener(new MessageEvent(type, { data }));
  }

  close() {
    this.closed = true;
    this.readyState = FakeEventSource.CLOSED;
  }

  /** The server answered: the stream is open. */
  open() {
    this.readyState = FakeEventSource.OPEN;
    this.onopen?.(new Event("open"));
  }

  /** One event, its data `data` as JSON (a string as it is). */
  message(data: unknown) {
    if (this.closed) return;
    const text = typeof data === "string" ? data : JSON.stringify(data);
    this.onmessage?.(new MessageEvent("message", { data: text }));
  }

  /** An error with the stream left in `readyState` (0: the browser reconnects, 2: closed). */
  fail(readyState: 0 | 2) {
    this.readyState = readyState;
    this.onerror?.(new Event("error"));
  }
}

/** EventSource is the fake, its instances cleared. */
export function installEventSource() {
  FakeEventSource.instances = [];
  vi.stubGlobal("EventSource", FakeEventSource);
}
