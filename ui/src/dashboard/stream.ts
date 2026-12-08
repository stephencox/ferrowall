// BaseWidget.js's `openEventSource()`/`closeEventSource()` and `onVisibilityChanged()`: a
// widget's server-sent stream, given 5 s to open (EventSource has no timeout of its own),
// tried again at most three times in all, its tries reset once it opens; a stream the
// server closes after opening is left closed (one refused before it opened is tried again
// when its 5 s are up), one the browser is reconnecting is left to it. The stream
// closes while the page is hidden and opens again when it is shown, and goes with the
// widget; each message's data is read as JSON, and one that isn't JSON is dropped. Named
// events (Live Log's `log` and `keepalive`) come with their type, `raw` hands the data
// unread, and `onClosed` hears when the stream is left closed.
import { useEffect, useRef } from "react";

const TIMEOUT_PERIOD = 5000;
const RETRY_LIMIT = 3;

export interface StreamOptions {
  /** Named event types listened to beside `message`. */
  events?: string[];
  /** Each event's data as the string it came as, not read as JSON. */
  raw?: boolean;
  /** The stream was left closed: closed by the server, or out of tries. */
  onClosed?: () => void;
}

export function useEventStream(
  path: string | null,
  onMessage: (data: unknown, type: string) => void,
  options: StreamOptions = {},
): void {
  const handler = useRef(onMessage);
  const closedHandler = useRef(options.onClosed);
  useEffect(() => {
    handler.current = onMessage;
    closedHandler.current = options.onClosed;
  });
  const raw = options.raw === true;
  const events = (options.events ?? []).join(",");

  useEffect(() => {
    if (path === null) return;
    let source: EventSource | null = null;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let retries = 0;
    let gone = false;

    const close = () => {
      clearTimeout(timer);
      if (source !== null) {
        source.close();
        source = null;
      }
    };

    const leave = () => {
      close();
      if (!gone) closedHandler.current?.();
    };

    const open = () => {
      close();
      if (gone || retries >= RETRY_LIMIT) return;
      const opened = new EventSource(path);
      source = opened;
      timer = setTimeout(() => {
        close();
        retries += 1;
        if (retries >= RETRY_LIMIT) leave();
        else open();
      }, TIMEOUT_PERIOD);
      let answered = false;
      opened.onopen = () => {
        answered = true;
        clearTimeout(timer);
        retries = 0;
      };
      const deliver = (event: MessageEvent, type: string) => {
        if (gone || source !== opened) return;
        const text = String(event.data);
        if (raw) {
          handler.current(text, type);
          return;
        }
        let data: unknown;
        try {
          data = JSON.parse(text);
        } catch {
          return;
        }
        handler.current(data, type);
      };
      opened.onmessage = (event: MessageEvent) => deliver(event, "message");
      for (const type of events.split(",").filter(Boolean))
        opened.addEventListener(type, (event: Event) =>
          deliver(event as MessageEvent, type),
        );
      opened.onerror = () => {
        // CONNECTING: the server ended the stream and the browser reconnects by itself.
        if (opened.readyState !== EventSource.CLOSED || source !== opened)
          return;
        if (answered) {
          leave();
        } else {
          // Refused before it opened (a 502 while the backend restarts): stock's
          // closeEventSource() leaves the open timer armed, so it is tried again.
          opened.close();
          source = null;
        }
      };
    };

    const visibility = () => {
      if (document.hidden) close();
      else open();
    };

    open();
    document.addEventListener("visibilitychange", visibility);
    return () => {
      gone = true;
      document.removeEventListener("visibilitychange", visibility);
      close();
    };
  }, [path, raw, events]);
}
