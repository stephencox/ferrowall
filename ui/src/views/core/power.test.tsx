import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { stubFetch, type Sent } from "../../test/recorded";
import { CoreHalt } from "./halt";
import { CoreReboot } from "./reboot";

let assign = vi.fn();

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  assign = vi.fn();
  vi.stubGlobal("location", { ...window.location, assign });
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const posts = (sent: Sent[], url: string) =>
  sent.filter((request) => request.url === url && request.method === "POST");
const polls = (sent: Sent[]) =>
  sent.filter((request) => request.url === "/" && request.method === "GET");

test("Reboot asks, posts once, waits 45 s and then polls / until it answers", async () => {
  let up = false;
  const sent = stubFetch(({ url }) => {
    if (url === "/api/core/system/reboot")
      return new Response('{"status":"ok"}', { status: 200 });
    if (url === "/" && up)
      return new Response("<html></html>", { status: 200 });
    return new Response("", { status: 502 });
  });
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(<CoreReboot />);
  expect(
    screen.getByText("Are you sure you want to reboot the system?"),
  ).toBeVisible();
  expect(screen.getByRole("link", { name: "No" })).toHaveAttribute("href", "/");
  await user.click(screen.getByRole("button", { name: "Yes" }));
  const dialog = await screen.findByRole("dialog", {
    name: "Your device is rebooting",
  });
  expect(dialog).toHaveTextContent(
    "The system is rebooting now, please wait...",
  );
  expect(screen.queryByRole("button", { name: /close/i })).toBeNull();
  await waitFor(() =>
    expect(posts(sent, "/api/core/system/reboot")).toHaveLength(1),
  );
  await act(() => vi.advanceTimersByTimeAsync(44_000));
  expect(polls(sent)).toHaveLength(0);
  await act(() => vi.advanceTimersByTimeAsync(1_000));
  expect(polls(sent)).toHaveLength(1);
  await act(() => vi.advanceTimersByTimeAsync(2_500));
  expect(polls(sent)).toHaveLength(2);
  expect(assign).not.toHaveBeenCalled();
  up = true;
  await act(() => vi.advanceTimersByTimeAsync(2_500));
  await waitFor(() => expect(assign).toHaveBeenCalledWith("/"));
  expect(posts(sent, "/api/core/system/reboot")).toHaveLength(1);
});

test("Power Off asks and posts once", async () => {
  const sent = stubFetch(({ url }) =>
    url === "/api/core/system/halt"
      ? new Response('{"status":"ok"}', { status: 200 })
      : new Response("", { status: 502 }),
  );
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  render(<CoreHalt />);
  expect(
    screen.getByText("Are you sure you want to power off the system?"),
  ).toBeVisible();
  expect(screen.getByRole("link", { name: "No" })).toHaveAttribute("href", "/");
  await user.click(screen.getByRole("button", { name: "Yes" }));
  const dialog = await screen.findByRole("dialog", {
    name: "Your device is powering off",
  });
  expect(dialog).toHaveTextContent("The system is powering off now.");
  await waitFor(() =>
    expect(posts(sent, "/api/core/system/halt")).toHaveLength(1),
  );
  await act(() => vi.advanceTimersByTimeAsync(120_000));
  expect(polls(sent)).toHaveLength(0);
  expect(sent).toHaveLength(1);
});

test("leaving Reboot stops the wait, even with a poll in flight", async () => {
  let answer: ((response: Response) => void) | undefined;
  const sent = stubFetch(({ url }) => {
    if (url === "/api/core/system/reboot")
      return new Response('{"status":"ok"}', { status: 200 });
    return new Response("", { status: 502 });
  });
  // The poll for "/" stays open until the test answers it.
  const fetch = vi.mocked(globalThis.fetch);
  const answered = fetch.getMockImplementation();
  fetch.mockImplementation((url, init) =>
    url === "/"
      ? new Promise<Response>((resolve) => {
          answer = resolve;
        })
      : (answered?.(url, init) ?? Promise.reject(new Error("no stub"))),
  );
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  const { unmount } = render(<CoreReboot />);
  await user.click(screen.getByRole("button", { name: "Yes" }));
  await act(() => vi.advanceTimersByTimeAsync(45_000));
  expect(polls(sent).length + (answer ? 1 : 0)).toBeGreaterThan(0);
  unmount();
  answer?.(new Response("<html></html>", { status: 200 }));
  await act(() => vi.advanceTimersByTimeAsync(10_000));
  expect(assign).not.toHaveBeenCalled();
});
