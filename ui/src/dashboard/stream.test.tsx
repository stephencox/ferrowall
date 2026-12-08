import { act, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { FakeEventSource, installEventSource } from "../test/eventSource";
import { useEventStream } from "./stream";

beforeEach(() => {
  installEventSource();
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function Streaming({
  path,
  onMessage,
  options,
}: {
  path: string | null;
  onMessage: (data: unknown, type: string) => void;
  options?: Parameters<typeof useEventStream>[2];
}) {
  useEventStream(path, onMessage, options);
  return null;
}

const streams = () => FakeEventSource.instances;

test("a stream opens on its path and hands each message's JSON", () => {
  const got: unknown[] = [];
  render(<Streaming path="/api/x" onMessage={(data) => got.push(data)} />);
  expect(streams().map((stream) => stream.url)).toEqual(["/api/x"]);
  act(() => {
    streams()[0]?.open();
    streams()[0]?.message({ a: 1 });
    streams()[0]?.message("not json");
  });
  expect(got).toEqual([{ a: 1 }]);
});

test("no path keeps the stream closed", () => {
  render(<Streaming path={null} onMessage={() => undefined} />);
  expect(streams()).toHaveLength(0);
});

test("a stream that never opens is tried three times, then left", async () => {
  vi.useFakeTimers();
  render(<Streaming path="/api/x" onMessage={() => undefined} />);
  expect(streams()).toHaveLength(1);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5000);
  });
  expect(streams()).toHaveLength(2);
  expect(streams()[0]?.closed).toBe(true);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5000);
  });
  expect(streams()).toHaveLength(3);
  expect(streams()[1]?.closed).toBe(true);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(10000);
  });
  expect(streams()).toHaveLength(3);
  expect(streams()[2]?.closed).toBe(true);
});

test("an open resets the tries", async () => {
  vi.useFakeTimers();
  render(<Streaming path="/api/x" onMessage={() => undefined} />);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5000);
  });
  expect(streams()).toHaveLength(2);
  act(() => {
    streams()[1]?.open();
    // The server ended the stream; the browser reconnects by itself.
    streams()[1]?.fail(0);
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(60000);
  });
  expect(streams()).toHaveLength(2);
  expect(streams()[1]?.closed).toBe(false);
});

test("a closed stream isn't reopened", async () => {
  vi.useFakeTimers();
  render(<Streaming path="/api/x" onMessage={() => undefined} />);
  act(() => {
    streams()[0]?.open();
    streams()[0]?.fail(2);
  });
  await act(async () => {
    await vi.advanceTimersByTimeAsync(60000);
  });
  expect(streams()).toHaveLength(1);
  expect(streams()[0]?.closed).toBe(true);
});

test("a hidden page closes the stream and showing it reopens", () => {
  let hidden = false;
  vi.spyOn(document, "hidden", "get").mockImplementation(() => hidden);
  render(<Streaming path="/api/x" onMessage={() => undefined} />);
  act(() => streams()[0]?.open());
  hidden = true;
  act(() => {
    document.dispatchEvent(new Event("visibilitychange"));
  });
  expect(streams()[0]?.closed).toBe(true);
  expect(streams()).toHaveLength(1);
  hidden = false;
  act(() => {
    document.dispatchEvent(new Event("visibilitychange"));
  });
  expect(streams()).toHaveLength(2);
  expect(streams()[1]?.url).toBe("/api/x");
  expect(streams()[1]?.closed).toBe(false);
});

test("leaving closes the stream and drops its messages", () => {
  const got: unknown[] = [];
  const { unmount } = render(
    <Streaming path="/api/x" onMessage={(data) => got.push(data)} />,
  );
  const stream = streams()[0];
  act(() => stream?.open());
  unmount();
  expect(stream?.closed).toBe(true);
  // A message the browser had queued before the close.
  stream?.onmessage?.(new MessageEvent("message", { data: '{"late":1}' }));
  expect(got).toEqual([]);
  act(() => {
    document.dispatchEvent(new Event("visibilitychange"));
  });
  expect(streams()).toHaveLength(1);
});

test("a stream refused before it opens is tried again, three times in all", async () => {
  vi.useFakeTimers();
  render(<Streaming path="/api/x" onMessage={() => undefined} />);
  // A 502 while the backend restarts: closed without ever opening.
  act(() => streams()[0]?.fail(2));
  expect(streams()[0]?.closed).toBe(true);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5000);
  });
  expect(streams()).toHaveLength(2);
  act(() => streams()[1]?.fail(2));
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5000);
  });
  expect(streams()).toHaveLength(3);
  act(() => streams()[2]?.fail(2));
  await act(async () => {
    await vi.advanceTimersByTimeAsync(60000);
  });
  expect(streams()).toHaveLength(3);
});

test("named events are handed with their type", () => {
  const got: Array<[unknown, string]> = [];
  render(
    <Streaming
      path="/api/log"
      onMessage={(data, type) => got.push([data, type])}
      options={{ events: ["log", "keepalive"] }}
    />,
  );
  act(() => {
    streams()[0]?.open();
    streams()[0]?.emit("log", '{"line":"a"}');
    streams()[0]?.message({ backlog: 1 });
  });
  expect(got).toEqual([
    [{ line: "a" }, "log"],
    [{ backlog: 1 }, "message"],
  ]);
});

test("raw hands the data as it came", () => {
  const got: Array<[unknown, string]> = [];
  render(
    <Streaming
      path="/api/log"
      onMessage={(data, type) => got.push([data, type])}
      options={{ events: ["keepalive"], raw: true }}
    />,
  );
  act(() => {
    streams()[0]?.open();
    streams()[0]?.emit("keepalive", "");
    streams()[0]?.message("not json");
  });
  expect(got).toEqual([
    ["", "keepalive"],
    ["not json", "message"],
  ]);
});

test("onClosed runs when the stream is left", async () => {
  vi.useFakeTimers();
  const closed = vi.fn();
  const { unmount } = render(
    <Streaming
      path="/api/x"
      onMessage={() => undefined}
      options={{ onClosed: closed }}
    />,
  );
  act(() => {
    streams()[0]?.open();
    streams()[0]?.fail(2);
  });
  expect(closed).toHaveBeenCalledTimes(1);
  unmount();
  const tries = vi.fn();
  render(
    <Streaming
      path="/api/y"
      onMessage={() => undefined}
      options={{ onClosed: tries }}
    />,
  );
  await act(async () => {
    await vi.advanceTimersByTimeAsync(10000);
  });
  expect(tries).not.toHaveBeenCalled();
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5000);
  });
  expect(tries).toHaveBeenCalledTimes(1);
});
