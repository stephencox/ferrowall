import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { answer, stubFetch, type Sent } from "../test/recorded";
import { StatusBanner, StatusDot, useSystemStatus } from "./SystemStatus";

const STATUS = "/api/core/system/status";
const DISMISS = "/api/core/system/dismiss_status";

/** The header's dot and the page's banner over one status, as the shell uses them. */
function Harness({ path }: { path: string }) {
  const { status, refused, reload } = useSystemStatus(path);
  return (
    <>
      <StatusDot status={status} refused={refused} onDismissed={reload} />
      <StatusBanner status={status} />
      <p>the page</p>
    </>
  );
}

/** The status answers: `byPath` by the asked path, then `fallback`. */
function serve(
  byPath: Record<string, string>,
  fallback: string,
  extra: (sent: Sent) => Response | undefined = () => undefined,
) {
  return stubFetch((sent) => {
    const own = extra(sent);
    if (own) return own;
    const url = new URL(sent.url, "http://box");
    if (url.pathname === STATUS) {
      const path = url.searchParams.get("path") ?? "";
      return answer(byPath[path] ?? fallback);
    }
    return new Response("", { status: 404 });
  });
}

const asked = (sent: Sent[]) =>
  sent.filter(
    (request) => new URL(request.url, "http://box").pathname === STATUS,
  );

test("the dot takes the top status's colour", async () => {
  serve({}, "power_system_status");
  const { unmount } = render(<Harness path="/ui/core/reboot" />);
  const dot = await screen.findByLabelText("Show system status");
  await waitFor(() => expect(dot).toHaveAttribute("data-status", "ERROR"));
  unmount();
  serve({}, "power_none_status");
  render(<Harness path="/ui/core/reboot" />);
  const quiet = await screen.findByLabelText("Show system status");
  await waitFor(() => expect(quiet).toHaveAttribute("data-status", "OK"));
});

test("the dialog lists what is pending by status, then priority", async () => {
  serve({}, "power_system_status");
  render(<Harness path="/ui/core/reboot" />);
  const dot = await screen.findByLabelText("Show system status");
  await waitFor(() => expect(dot).toHaveAttribute("data-status", "ERROR"));
  await userEvent.click(dot);
  const dialog = await screen.findByRole("dialog", { name: "System Status" });
  const links = within(dialog).getAllByRole("link");
  expect(links.map((link) => link.getAttribute("href"))).toEqual([
    "/ui/diagnostics/log/core/firewall",
    "/crash_reporter.php",
  ]);
  expect(links[0]).toHaveTextContent(/Firewall\s*\(\d+ \w+ ago\)/);
  expect(links[1]).toHaveTextContent(/Crash Reporter\s*\(\d+ \w+ ago\)/);
  expect(within(dialog).getByRole("button", { name: "Close" })).toBeVisible();
});

test("with nothing pending the dialog says so", async () => {
  serve({}, "power_none_status");
  render(<Harness path="/ui/core/reboot" />);
  const dot = await screen.findByLabelText("Show system status");
  await waitFor(() => expect(dot).toHaveAttribute("data-status", "OK"));
  await userEvent.click(dot);
  const dialog = await screen.findByRole("dialog", { name: "System Status" });
  expect(within(dialog).getByText("System")).toBeVisible();
  expect(within(dialog).getByText("No pending messages.")).toBeVisible();
});

test("a status message shows as text", async () => {
  serve({}, "power_system_status");
  render(<Harness path="/ui/core/reboot" />);
  const dot = await screen.findByLabelText("Show system status");
  await waitFor(() => expect(dot).toHaveAttribute("data-status", "ERROR"));
  await userEvent.click(dot);
  const dialog = await screen.findByRole("dialog", { name: "System Status" });
  expect(
    within(dialog).getByText(/lab rule <one> & two/, {
      normalizer: (text) => text,
    }),
  ).toBeVisible();
  expect(dialog.querySelector("one")).toBeNull();
});

test("dismiss posts the subject as a form and reloads", async () => {
  const sent = serve({}, "power_system_status", (request) =>
    new URL(request.url, "http://box").pathname === DISMISS
      ? new Response('{"status":"ok"}', { status: 200 })
      : undefined,
  );
  render(<Harness path="/ui/core/reboot" />);
  const dot = await screen.findByLabelText("Show system status");
  await waitFor(() => expect(dot).toHaveAttribute("data-status", "ERROR"));
  await userEvent.click(dot);
  const dialog = await screen.findByRole("dialog", { name: "System Status" });
  const dismiss = within(dialog).getAllByRole("button", { name: "Dismiss" });
  expect(dismiss).toHaveLength(2);
  await userEvent.click(dismiss[0] as HTMLElement);
  await waitFor(() =>
    expect(sent.filter((request) => request.url === DISMISS)).toHaveLength(1),
  );
  const posted = sent.find((request) => request.url === DISMISS);
  expect(posted?.method).toBe("POST");
  expect(posted?.headers.get("content-type")).toBe(
    "application/x-www-form-urlencoded",
  );
  expect(posted?.body).toBe("subject=firewall");
  await waitFor(() => expect(asked(sent)).toHaveLength(2));
});

test("a banner shows above the page it is scoped to only", async () => {
  serve(
    {
      "/ui/unbound/general": "power_system_status_path_unbound",
      "/ui/core/reboot": "power_system_status_path_other",
    },
    "power_system_status",
  );
  const banner =
    "The configuration contains manual overwrites, these may interfere with the settings configured here.";
  const { unmount } = render(<Harness path="/ui/unbound/general" />);
  expect(await screen.findByText(banner)).toBeVisible();
  expect(screen.getByRole("alert")).toHaveTextContent(banner);
  await userEvent.click(screen.getByLabelText("Show system status"));
  const dialog = await screen.findByRole("dialog", { name: "System Status" });
  expect(within(dialog).queryByText(banner)).toBeNull();
  unmount();
  render(<Harness path="/ui/core/reboot" />);
  await waitFor(() =>
    expect(screen.getByLabelText("Show system status")).toHaveAttribute(
      "data-status",
      "ERROR",
    ),
  );
  expect(screen.queryByText(banner)).toBeNull();
});

test("a refused status leaves the dot inert", async () => {
  const sent = stubFetch(() => new Response("", { status: 403 }));
  render(<Harness path="/ui/core/reboot" />);
  expect(await screen.findByText("the page")).toBeVisible();
  const dot = await screen.findByLabelText("Show system status");
  await waitFor(() => expect(dot).toHaveAttribute("data-status", "refused"));
  await userEvent.click(dot);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(asked(sent)).toHaveLength(1);
});

test("the status never follows a redirect: an ACL refusal is refused, nothing left pending", async () => {
  const inits: RequestInit[] = [];
  vi.stubGlobal(
    "fetch",
    vi.fn((_url: string, init: RequestInit = {}) => {
      inits.push(init);
      // fetch() with redirect "error" rejects on the ACL's redirect to "/".
      return Promise.reject(new TypeError("Failed to fetch"));
    }),
  );
  render(<Harness path="/ui/core/reboot" />);
  const dot = await screen.findByLabelText("Show system status");
  await waitFor(() => expect(dot).toHaveAttribute("data-status", "refused"));
  expect(inits).toHaveLength(1);
  expect(inits[0]?.redirect).toBe("error");
});

test("a page's banner goes as soon as the next page is shown", async () => {
  let later: ((response: Response) => void) | undefined;
  stubFetch(() => new Response("", { status: 404 }));
  vi.mocked(globalThis.fetch).mockImplementation((url) => {
    const href =
      typeof url === "string" ? url : url instanceof URL ? url.href : url.url;
    const path = new URL(href, "http://box").searchParams.get("path");
    if (path === "/ui/unbound/general")
      return Promise.resolve(answer("power_system_status_path_unbound"));
    // The next page's status is slow to come.
    return new Promise<Response>((resolve) => {
      later = resolve;
    });
  });
  const banner =
    "The configuration contains manual overwrites, these may interfere with the settings configured here.";
  const { rerender } = render(<Harness path="/ui/unbound/general" />);
  expect(await screen.findByText(banner)).toBeVisible();
  rerender(<Harness path="/ui/core/reboot" />);
  expect(screen.queryByText(banner)).toBeNull();
  later?.(answer("power_system_status_path_other"));
  await waitFor(() =>
    expect(screen.getByLabelText("Show system status")).toHaveAttribute(
      "data-status",
      "ERROR",
    ),
  );
  expect(screen.queryByText(banner)).toBeNull();
});
