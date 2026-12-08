import { act, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { MenuEntry } from "../../shell/types";
import { FakeEventSource, installEventSource } from "../../test/eventSource";
import { renderWidget } from "../../test/widget";
import { LiveLog } from "./LiveLog";

beforeEach(() => installEventSource());
afterEach(() => vi.unstubAllGlobals());

const MENU_PATH = "/ferrowall/menu";
const TRANSLATIONS = {
  title: "Live Log",
  noaccess: "No access",
  nosources: "No log sources available",
  source: "Log source",
  severity: "Severity threshold",
  severityemergency: "Emergency",
  severityalert: "Alert",
  severitycritical: "Critical",
  severityerror: "Error",
  severitywarning: "Warning",
  severitynotice: "Notice",
  severityinformational: "Informational",
  severitydebug: "Debug",
  searchfilter: "Search filter",
  searchfilterplaceholder: "e.g. dhcp error",
  linecount: "Lines to show",
  sourcelabel: "Source",
  thresholdlabel: "Threshold",
  lineslabel: "Lines",
  filterlabel: "Filter",
};
const entry = (
  Id: string,
  VisibleName: string,
  Url: string,
  Children: MenuEntry[] = [],
): MenuEntry => ({
  Id,
  VisibleName,
  Url,
  CssClass: "",
  Visibility: "",
  Selected: false,
  Children,
  isVisible: true,
});
const MENU = [
  entry("System", "System", "", [
    entry("LogFiles", "Log Files", "", [
      entry("General", "General", "/ui/diagnostics/log/core/system"),
      entry("Backend", "Backend", "/ui/diagnostics/log/core/configd"),
    ]),
  ]),
  entry("Services", "Services", "", [
    entry("Dnsmasq", "Dnsmasq DNS & DHCP", "", [
      entry("Log", "Log File", "/ui/diagnostics/log/core/dnsmasq"),
    ]),
  ]),
];

async function streaming(config: Record<string, unknown> = {}, menu = MENU) {
  const before = FakeEventSource.instances.length;
  const drawn = renderWidget(
    LiveLog,
    { [MENU_PATH]: menu },
    { translations: TRANSLATIONS, config },
  );
  await vi.waitFor(() =>
    expect(FakeEventSource.instances.length).toBe(before + 1),
  );
  const stream = FakeEventSource.instances.at(-1) as FakeEventSource;
  act(() => stream.open());
  return { ...drawn, stream };
}

const lines = () =>
  screen
    .getAllByRole("row")
    .slice(1)
    .map((row) => row.textContent);

test("the system log by default", async () => {
  const { stream } = await streaming();
  expect(stream.url).toBe(
    "/api/diagnostics/log/core/system/live?offset=25&searchPhrase=&severity=Emergency%2CAlert%2CCritical%2CError%2CWarning%2CNotice",
  );
  expect(
    screen.getByText("Source: System: General | Threshold: Notice | Lines: 25"),
  ).toBeVisible();
  expect(LiveLog.maxHeight).toBe(650);
  expect(LiveLog.optionsFrom).toBe(MENU_PATH);
});

test("entries newest on top, the line count kept", async () => {
  const { stream } = await streaming({ lineCount: "5" });
  const send = (type: string, data: unknown) =>
    act(() =>
      stream.emit(type, typeof data === "string" ? data : JSON.stringify(data)),
    );
  act(() => {
    stream.message({
      timestamp: "2026-12-08T10:00:00",
      severity: "Notice",
      process_name: "sshd",
      line: "backlog one",
    });
    stream.message({
      timestamp: "t2",
      severity: "null",
      process_name: "",
      line: "backlog two",
    });
  });
  expect(lines()).toEqual([
    "t2 · backlog two",
    "2026-12-08T10:00:00 · Notice · sshd · backlog one",
  ]);
  send("log", { timestamp: "t3", line: "live one" });
  // Once live, backlog messages and keepalives are ignored.
  act(() => stream.message({ timestamp: "t9", line: "stale" }));
  send("keepalive", "");
  expect(lines()[0]).toBe("t3 · live one");
  expect(lines()).not.toContain("t9 · stale");
  for (const n of [4, 5, 6, 7])
    send("log", { timestamp: `t${n}`, line: `live ${n}` });
  expect(lines()).toHaveLength(5);
  expect(lines()[0]).toBe("t7 · live 7");
});

test("a log line's markup is text", async () => {
  const { stream } = await streaming();
  act(() => stream.message({ timestamp: "t", line: "&lt;b&gt;x&lt;/b&gt;" }));
  expect(lines()).toEqual(["t · <b>x</b>"]);
  expect(document.querySelector("section b")).toBeNull();
});

test("no log source says No access", async () => {
  renderWidget(
    LiveLog,
    { [MENU_PATH]: [entry("System", "System", "/ui/system")] },
    { translations: TRANSLATIONS },
  );
  expect(await screen.findByText("No access")).toBeVisible();
  expect(FakeEventSource.instances).toHaveLength(0);
});

test("an entry that isn't JSON, or a stream closed before data, says No access", async () => {
  const first = await streaming();
  act(() => first.stream.message("<html>denied</html>"));
  expect(screen.getByText("No access")).toBeVisible();
  expect(first.stream.closed).toBe(true);
  first.unmount();
  const second = await streaming();
  act(() => second.stream.fail(2));
  expect(screen.getByText("No access")).toBeVisible();
});

test("a saved source the user can't reach falls back to system", async () => {
  const { stream } = await streaming({ source: "audit" });
  expect(stream.url).toMatch(/^\/api\/diagnostics\/log\/core\/system\/live\?/);
});

test("changed options restart the stream", async () => {
  const { redraw } = await streaming();
  redraw({
    config: {
      source: "dnsmasq",
      lineCount: "5",
      severity: "Error",
      searchFilter: "dhcp error",
    },
  });
  await vi.waitFor(() => expect(FakeEventSource.instances).toHaveLength(2));
  expect(FakeEventSource.instances[0]?.closed).toBe(true);
  expect(FakeEventSource.instances[1]?.url).toBe(
    "/api/diagnostics/log/core/dnsmasq/live?offset=5&searchPhrase=dhcp%20error&severity=Emergency%2CAlert%2CCritical%2CError",
  );
  expect(
    screen.getByText(
      "Source: Services: Dnsmasq DNS & DHCP | Threshold: Error | Lines: 5 | Filter: dhcp error",
    ),
  ).toBeVisible();
});

test("the options", () => {
  const options = LiveLog.options?.(TRANSLATIONS, MENU);
  expect(options?.source).toEqual({
    title: "Log source",
    type: "select",
    options: [
      { value: "system", label: "System: General" },
      { value: "configd", label: "System: Backend" },
      { value: "dnsmasq", label: "Services: Dnsmasq DNS & DHCP" },
    ],
    default: "system",
  });
  expect(options?.severity?.default).toBe("Notice");
  expect(options?.severity?.options?.map((choice) => choice.label)).toEqual([
    "Emergency",
    "Alert",
    "Critical",
    "Error",
    "Warning",
    "Notice",
    "Informational",
    "Debug",
  ]);
  expect(options?.lineCount).toMatchObject({
    type: "select",
    default: "25",
    options: ["5", "10", "25", "50", "100"].map((value) => ({
      value,
      label: value,
    })),
  });
  expect(options?.searchFilter).toEqual({
    title: "Search filter",
    type: "text",
    placeholder: "e.g. dhcp error",
    default: "",
  });
  expect(LiveLog.options?.(TRANSLATIONS, [])?.source?.options).toEqual([
    { value: "", label: "No log sources available" },
  ]);
});
