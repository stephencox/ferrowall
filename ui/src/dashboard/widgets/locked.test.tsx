import { act, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";
import { call } from "../../api";
import { renderWidget } from "../../test/widget";
import { useWidgetLoad, type WidgetProps } from "../Widget";
import { useLocked } from "./locked";

afterEach(() => vi.unstubAllGlobals());

function Acting({ tick }: WidgetProps) {
  const locked = useLocked(tick);
  const data = useWidgetLoad(
    locked.key,
    "list",
    locked.loading(() => call<{ n: number }>("GET", "/api/list")),
  );
  return (
    <>
      <span>{`list ${data?.n ?? "none"}`}</span>
      <span>{`busy ${locked.busy ?? "free"}`}</span>
      <button
        type="button"
        onClick={() =>
          void locked.run("act", () => call("POST", "/api/act", {}))
        }
      >
        act
      </button>
    </>
  );
}

test("the lock holds until the refreshed list has answered", async () => {
  const pending: Array<() => void> = [];
  let lists = 0;
  let acts = 0;
  const { redraw } = renderWidget({ component: Acting }, {});
  vi.stubGlobal(
    "fetch",
    vi.fn((url: string) => {
      if (url === "/api/act") acts += 1;
      else lists += 1;
      const n = lists;
      return new Promise<Response>((resolve) => {
        pending.push(() =>
          resolve(new Response(JSON.stringify({ n }), { status: 200 })),
        );
      });
    }),
  );
  redraw({ tick: 1 });
  await act(async () => {
    pending.shift()?.();
    await Promise.resolve();
  });
  await screen.findByText("list 1");
  await userEvent.click(screen.getByRole("button", { name: "act" }));
  expect(screen.getByText("busy act")).toBeVisible();
  // The action answers; the list is asked again but hasn't answered.
  await act(async () => {
    pending.shift()?.();
    await Promise.resolve();
  });
  await vi.waitFor(() => expect(lists).toBe(2));
  expect(screen.getByText("busy act")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "act" }));
  expect(acts).toBe(1);
  await act(async () => {
    pending.shift()?.();
    await Promise.resolve();
  });
  await screen.findByText("busy free");
  expect(screen.getByText("list 2")).toBeVisible();
});
