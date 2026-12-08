// BaseWidget.js's `openEventSource()`/`closeEventSource()` and `onVisibilityChanged()`: a
// widget's server-sent stream, given 5 s to open (EventSource has no timeout of its own),
// tried again at most three times in all, its tries reset once it opens; a stream the
// server closes after opening is left closed (one refused before it opened is tried again
// when its 5 s are up), one the browser is reconnecting is left to it. The stream
// closes while the page is hidden and opens again when it is shown, and goes with the
// widget; each message's data is read as JSON, and one that isn't JSON is dropped.
import { useEffect, useRef } from "react";

const TIMEOUT_PERIOD = 5000;
const RETRY_LIMIT = 3;

export function useEventStream(
  path: string | null,
  onMessage: (data: unknown) => void,
): void {
  const handler = useRef(onMessage);
  useEffect(() => {
    handler.current = onMessage;
  });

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

    const open = () => {
      close();
      if (gone || retries >= RETRY_LIMIT) return;
      const opened = new EventSource(path);
      source = opened;
      timer = setTimeout(() => {
        close();
        retries += 1;
        open();
      }, TIMEOUT_PERIOD);
      let answered = false;
      opened.onopen = () => {
        answered = true;
        clearTimeout(timer);
        retries = 0;
      };
      opened.onmessage = (event: MessageEvent) => {
        if (gone || source !== opened) return;
        let data: unknown;
        try {
          data = JSON.parse(String(event.data));
        } catch {
          return;
        }
        handler.current(data);
      };
      opened.onerror = () => {
        // CONNECTING: the server ended the stream and the browser reconnects by itself.
        if (opened.readyState !== EventSource.CLOSED || source !== opened)
          return;
        if (answered) {
          close();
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
  }, [path]);
}
