import { act, render, screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { useTick, useWidgetData, useWidgetLoad, WidgetFrame } from "./Widget";

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const controls = {
  onRemove: () => undefined,
  onMove: () => undefined,
  onWidth: () => undefined,
};

function framed(children: React.ReactNode, tickTimeout = 10) {
  return render(frame(children, tickTimeout));
}

function frame(children: React.ReactNode, tickTimeout = 10) {
  return (
    <WidgetFrame
      title="widget"
      link=""
      editing={false}
      controls={controls}
      tickTimeout={tickTimeout}
    >
      {children}
    </WidgetFrame>
  );
}

/** fetch() answering each GET with the next of `answers`, after `delay` ms. */
function answering(answers: unknown[], delay = 0) {
  const asked: number[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(() => {
      asked.push(Date.now());
      const answer = answers[Math.min(asked.length - 1, answers.length - 1)];
      return new Promise<Response>((resolve) =>
        setTimeout(
          () => resolve(new Response(JSON.stringify(answer), { status: 200 })),
          delay,
        ),
      );
    }),
  );
  return asked;
}

/** `ms` of time passing, React drawing between steps as a browser would. */
async function elapse(ms: number, step = 100) {
  for (let done = 0; done < ms; done += step)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(Math.min(step, ms - done));
    });
}

function Reading() {
  const tick = useTick();
  const data = useWidgetData<{ v?: number }>("/api/lab/read", tick);
  if (data && data.v === undefined) throw new Error("no v");
  return <span>{data ? `ok ${data.v}` : "waiting"}</span>;
}

test("a slow answer holds the next tick", async () => {
  vi.useFakeTimers();
  const asked = answering([{ v: 1 }], 15000);
  framed(<Reading />);
  const start = Date.now();
  await elapse(24900);
  expect(asked).toHaveLength(1);
  await elapse(100);
  expect(asked.map((at) => at - start)).toEqual([0, 25000]);
});

test("a widget that failed to draw recovers on its next answer", async () => {
  vi.useFakeTimers();
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  answering([{}, { v: 1 }]);
  framed(<Reading />);
  await elapse(1);
  expect(screen.getByText("Failed to load widget")).toBeTruthy();
  await elapse(10200);
  expect(screen.getByText("ok 1")).toBeTruthy();
  expect(screen.queryByText("Failed to load widget")).toBeNull();
});

function Counting() {
  return <span>{`tick ${useTick()}`}</span>;
}

test("a widget without requests still ticks", async () => {
  vi.useFakeTimers();
  framed(<Counting />, 3);
  expect(screen.getByText("tick 0")).toBeTruthy();
  await elapse(6000);
  expect(screen.getByText("tick 2")).toBeTruthy();
});

test("a request that never answers fails after 20 s, and the next tick asks again", async () => {
  vi.useFakeTimers();
  const asked: number[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn(() => {
      asked.push(Date.now());
      return new Promise<Response>(() => undefined);
    }),
  );
  framed(<Reading />);
  const start = Date.now();
  await elapse(19900);
  expect(screen.queryByText("Failed to load widget")).toBeNull();
  await elapse(200);
  expect(screen.getByText("Failed to load widget")).toBeTruthy();
  await elapse(10000);
  expect(asked.map((at) => at - start)).toEqual([0, 30000]);
});

function Loading({ k, load }: { k: string; load: () => Promise<string> }) {
  const data = useWidgetLoad(useTick(), k, load);
  return <span>{data ?? "waiting"}</span>;
}

test("a load runs each tick and when its key changes", async () => {
  vi.useFakeTimers();
  const keys: string[] = [];
  const load = (k: string) => () => {
    keys.push(k);
    return Promise.resolve(`loaded ${k}`);
  };
  const view = framed(<Loading k="a" load={load("a")} />);
  await elapse(100);
  expect(screen.getByText("loaded a")).toBeTruthy();
  view.rerender(frame(<Loading k="b" load={load("b")} />));
  await elapse(100);
  expect(screen.getByText("loaded b")).toBeTruthy();
  expect(keys).toEqual(["a", "b"]);
  await elapse(10000);
  expect(keys).toEqual(["a", "b", "b"]);
});

test("a load that fails or hangs is as a request", async () => {
  vi.useFakeTimers();
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  const failing = framed(
    <Loading k="f" load={() => Promise.reject(new Error("no"))} />,
  );
  await elapse(100);
  expect(screen.getByText("Failed to load widget")).toBeTruthy();
  failing.unmount();
  let calls = 0;
  framed(
    <Loading
      k="h"
      load={() => {
        calls += 1;
        return new Promise<string>(() => undefined);
      }}
    />,
  );
  await elapse(19900);
  expect(screen.queryByText("Failed to load widget")).toBeNull();
  await elapse(200);
  expect(screen.getByText("Failed to load widget")).toBeTruthy();
  await elapse(10000);
  expect(calls).toBe(2);
});
