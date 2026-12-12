import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, test, vi } from "vitest";
import { call } from "../../api";
import { recording, stubFetch, type Sent } from "../../test/recorded";
import { DiagnosticsLog } from "./log";

const RANGE = [
  "Emergency",
  "Alert",
  "Critical",
  "Error",
  "Warning",
  "Notice",
  "Informational",
  "Debug",
];

function serve() {
  return stubFetch(({ url }) => {
    if (url.startsWith("/api/diagnostics/log/") && url.endsWith("/clear"))
      return new Response('{"status":"ok"}', { status: 200 });
    if (url.startsWith("/api/diagnostics/log/"))
      return new Response(recording("log_boot_search").body, { status: 200 });
    return new Response("", { status: 404 });
  });
}

/** The bodies of the searches sent so far. */
const searches = (sent: Sent[], scope = "system") =>
  sent
    .filter(({ url }) => url === `/api/diagnostics/log/core/${scope}`)
    .map(({ body }) => JSON.parse(body ?? "{}") as Record<string, unknown>);

const at = (path: string) => window.history.replaceState(null, "", path);

beforeEach(() => {
  try {
    localStorage.clear();
  } catch {
    // no storage in this environment
  }
});

/** The recorded boot log's first line (its pid is the recording boot's). */
const FIRST =
  (
    JSON.parse(recording("log_boot_search").body) as {
      rows: { line: string }[];
    }
  ).rows[0]?.line ?? "";

test("the log page filters by severity and text", async () => {
  at("/ui/diagnostics/log/core/system");
  const sent = serve();
  render(<DiagnosticsLog />);
  expect((await screen.findAllByText(FIRST))[0]).toBeVisible();
  // The system log starts at Notice: every severity up to it, from the last day.
  const first = searches(sent)[0] ?? {};
  expect(first.severity).toEqual(RANGE.slice(0, 6));
  const day = Date.now() / 1000 - 86400;
  expect(Math.abs(Number(first.validFrom) - day)).toBeLessThan(60);

  await userEvent.selectOptions(screen.getByLabelText("Severity"), "Error");
  await waitFor(() =>
    expect(searches(sent).at(-1)?.severity).toEqual(RANGE.slice(0, 4)),
  );
  await userEvent.selectOptions(screen.getByLabelText("History"), "all");
  await waitFor(() =>
    expect(searches(sent).at(-1)).not.toHaveProperty("validFrom"),
  );

  await userEvent.type(screen.getByPlaceholderText("Search"), "dhcp");
  await waitFor(
    () => expect(searches(sent).at(-1)?.searchPhrase).toBe("dhcp"),
    { timeout: 3000 },
  );

  // Exact severities instead of a range.
  await userEvent.click(screen.getByRole("button", { name: "Multiselect" }));
  const exact = screen.getByLabelText("Severity");
  await userEvent.deselectOptions(exact, "Error");
  await userEvent.selectOptions(exact, ["Warning", "Debug"]);
  await waitFor(() =>
    expect(searches(sent).at(-1)?.severity).toEqual(["Warning", "Debug"]),
  );
});

test("each log url reads its own scope", async () => {
  for (const scope of [
    "audit",
    "configd",
    "boot",
    "system",
    "lighttpd",
    "pkg",
    "gateways",
    "routing",
  ]) {
    at(`/ui/diagnostics/log/core/${scope}`);
    const sent = serve();
    const { unmount } = render(<DiagnosticsLog />);
    await waitFor(() => expect(searches(sent, scope)).not.toHaveLength(0));
    // Warning by default; the system log starts at Notice.
    const upTo = scope === "system" ? 6 : 5;
    expect(searches(sent, scope)[0]?.severity).toEqual(RANGE.slice(0, upTo));
    unmount();
  }
});

test("flushing the log asks first", async () => {
  at("/ui/diagnostics/log/core/routing");
  const sent = serve();
  render(<DiagnosticsLog />);
  await screen.findAllByText(FIRST);
  await userEvent.click(screen.getByRole("button", { name: "Clear log" }));
  const ask = await screen.findByRole("dialog", { name: "Log" });
  expect(ask).toHaveTextContent("Do you really want to flush this log?");
  await userEvent.click(within(ask).getByRole("button", { name: "Yes" }));
  await waitFor(() =>
    expect(sent.map(({ method, url }) => `${method} ${url}`)).toContain(
      "POST /api/diagnostics/log/core/routing/clear",
    ),
  );
});

test("the download link carries the search and severities", async () => {
  at("/ui/diagnostics/log/core/audit");
  serve();
  render(<DiagnosticsLog />);
  await screen.findAllByText(FIRST);
  await userEvent.type(screen.getByPlaceholderText("Search"), "a b");
  await waitFor(
    () =>
      expect(
        screen.getByRole("link", { name: "Download selection" }),
      ).toHaveAttribute(
        "href",
        "/api/diagnostics/log/core/audit/export?searchPhrase=a%20b&severity=Emergency%2CAlert%2CCritical%2CError%2CWarning",
      ),
    { timeout: 3000 },
  );
});

test("a log with a service shows its widget", async () => {
  at("/ui/diagnostics/log/core/ipsec");
  const sent = serve();
  render(<DiagnosticsLog />);
  await waitFor(() =>
    expect(
      sent.filter(({ url }) => url === "/api/ipsec/service/status"),
    ).toHaveLength(1),
  );
});

test("a log without a service asks for none", async () => {
  at("/ui/diagnostics/log/core/system");
  const sent = serve();
  render(<DiagnosticsLog />);
  await waitFor(() => expect(searches(sent).length).toBeGreaterThan(0));
  expect(sent.some(({ url }) => url.includes("/service/status"))).toBe(false);
});

describe("a revisited log", () => {
  const SYSTEM = "/api/diagnostics/log/core/system";

  /** A first visit to the system log, answered with the recorded lines, then left. */
  async function visited() {
    at("/ui/diagnostics/log/core/system");
    serve();
    const { unmount } = render(<DiagnosticsLog />);
    await screen.findAllByText(FIRST);
    unmount();
  }

  /** Fetch stubbed so the searches wait until the test answers them. */
  function held() {
    const bodies: Record<string, unknown>[] = [];
    const replies: ((response: Response) => void)[] = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(
        (url: string, init: RequestInit = {}) =>
          new Promise<Response>((reply) => {
            if (url !== SYSTEM) return;
            bodies.push(
              JSON.parse(String(init.body)) as Record<string, unknown>,
            );
            replies.push(reply);
          }),
      ),
    );
    return {
      bodies,
      answer(response: Response) {
        replies.shift()?.(response);
      },
    };
  }

  const root = () => document.querySelector<HTMLElement>("[data-grid]");

  test("shows its last lines at once, though its validFrom moved on", async () => {
    await visited();
    // A second later: the search's validFrom is not the first visit's.
    const later = Date.now() + 1000;
    vi.spyOn(Date, "now").mockReturnValue(later);
    const fetched = held();
    render(<DiagnosticsLog />);
    expect(screen.getAllByText(FIRST)[0]).toBeVisible();
    expect(root()).toHaveAttribute("data-refreshing");
    expect(
      screen.getByRole("progressbar", { name: "Updating" }),
    ).toBeInTheDocument();
    // What is sent is stock's search, from now.
    expect(fetched.bodies).toHaveLength(1);
    expect(fetched.bodies[0]?.validFrom).toBe(later / 1000 - 86400);
    expect(fetched.bodies[0]?.severity).toEqual(RANGE.slice(0, 6));
    fetched.answer(
      new Response(
        JSON.stringify({ rows: [], rowCount: 0, total: 0, current: 1 }),
        { status: 200 },
      ),
    );
    await waitFor(() => expect(root()).not.toHaveAttribute("data-refreshing"));
    expect(screen.queryByText(FIRST)).toBeNull();
  });

  test("kept lines are those of the same History choice", async () => {
    await visited();
    store("log_validFrom_filter_core_system", "week");
    held();
    render(<DiagnosticsLog />);
    expect(
      screen.getByRole("progressbar", { name: "Loading" }),
    ).toBeInTheDocument();
    expect(screen.queryByText(FIRST)).toBeNull();
  });

  test("a write drops the kept lines", async () => {
    await visited();
    serve();
    await call("POST", `${SYSTEM}/clear`, {});
    held();
    render(<DiagnosticsLog />);
    expect(
      screen.getByRole("progressbar", { name: "Loading" }),
    ).toBeInTheDocument();
    expect(screen.queryByText(FIRST)).toBeNull();
    expect(root()).not.toHaveAttribute("data-refreshing");
  });
});

function store(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // no storage in this environment
  }
}
