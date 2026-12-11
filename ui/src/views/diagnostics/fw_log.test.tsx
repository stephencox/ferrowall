import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { stubFetch, type Sent } from "../../test/recorded";
import { DiagnosticsFwLog } from "./fw_log";

const API = "/api/diagnostics/";

const record = (digest: string, extra: Record<string, string>) => ({
  __digest__: digest,
  __timestamp__: "2026-11-21T13:10:16",
  __host__: "OPNsense.internal",
  __spec__: "",
  interface: "vtnet0",
  dir: "out",
  ipversion: "4",
  protoname: "tcp",
  src: "10.0.2.15",
  srcport: "44012",
  dst: "192.0.2.99",
  dstport: "9",
  action: "block",
  label: "lab_block_log",
  rid: "54e566dc-0f93-4bb7-978e-d27235d4c93a",
  ...extra,
});

const BLOCK = record("d2", {});
const PASS = record("d1", {
  action: "pass",
  dst: "192.0.2.1",
  dstport: "443",
  label: "let out anything from firewall host itself",
});

function serve() {
  return stubFetch(({ url, method }) => {
    const json = (value: unknown) =>
      new Response(JSON.stringify(value), { status: 200 });
    if (url.startsWith(`${API}interface/get_interface_names`))
      return json({ vtnet0: "LAN", lo0: "Loopback" });
    if (url.startsWith(`${API}firewall/log`)) return json([BLOCK, PASS]);
    if (url.startsWith(`${API}lvtemplate/search_item`))
      return json({ rows: [], rowCount: 0, total: 0, current: 1 });
    if (url.startsWith(`${API}lvtemplate/add_item`) && method === "POST")
      return json({
        result: "saved",
        uuid: "00000000-0000-4000-8000-000000000001",
      });
    if (url.startsWith(`${API}dns/reverse_lookup`))
      return json({ "10.0.2.15": "fw.lab", "192.0.2.99": "192.0.2.99" });
    return new Response("", { status: 404 });
  });
}

const logReads = (sent: Sent[]) =>
  sent.filter((request) => request.url.startsWith(`${API}firewall/log`));

beforeEach(() =>
  window.history.replaceState({}, "", "/ui/diagnostics/firewall/log"),
);

test("the live view filters and pauses", async () => {
  const sent = serve();
  render(<DiagnosticsFwLog />);
  const block = (await screen.findByText("192.0.2.99:9")).closest("tr");
  if (!block) throw new Error("no row");
  expect(within(block).getByText("LAN")).toBeVisible();
  expect(within(block).getByText("TCP")).toBeVisible();
  expect(within(block).getByText("10.0.2.15:44012")).toBeVisible();
  expect(within(block).getByText("block")).toBeVisible();
  // The seed: the newest 10000 entries.
  expect(logReads(sent)[0]?.url).toContain("limit=10000");

  // A filter narrows the rows, shown as a chip; removing it shows them all again.
  await userEvent.selectOptions(screen.getByLabelText("Filter field"), "dst");
  await userEvent.selectOptions(screen.getByLabelText("Filter operator"), "=");
  await userEvent.type(screen.getByLabelText("Filter value"), "192.0.2.1");
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  expect(await screen.findByText("dst is “192.0.2.1”")).toBeVisible();
  await waitFor(() => expect(screen.queryByText("192.0.2.99:9")).toBeNull());
  expect(screen.getByText("192.0.2.1:443")).toBeVisible();

  // Saved as a template: the filters as the stock page writes them.
  await userEvent.click(screen.getByRole("button", { name: "New template" }));
  await userEvent.type(screen.getByLabelText("Template name..."), "lab");
  await userEvent.click(screen.getByRole("button", { name: "Save template" }));
  await waitFor(() =>
    expect(
      sent
        .filter((request) =>
          request.url.startsWith(`${API}lvtemplate/add_item`),
        )
        .map((request) => JSON.parse(request.body ?? "{}") as unknown),
    ).toEqual([{ template: { name: "lab", filters: "dst=192.0.2.1", or: 0 } }]),
  );

  await userEvent.click(screen.getByRole("button", { name: "Remove filter" }));
  expect(await screen.findByText("192.0.2.99:9")).toBeVisible();

  // Auto-refresh polls each second; unchecked, it stops.
  await waitFor(() => expect(logReads(sent).length).toBeGreaterThan(1), {
    timeout: 2500,
  });
  await userEvent.click(screen.getByLabelText("Auto-refresh"));
  const reads = logReads(sent).length;
  await new Promise((resolve) => setTimeout(resolve, 1500));
  expect(logReads(sent)).toHaveLength(reads);
});

test("the hash's first filter is cleaned as the stock page cleans it", async () => {
  // GHSA-jc2q-xwmc-r3wh (26.7.11): the field keeps word characters only, the operator and
  // value are HTML-escaped as $('<div>').text(...).html() escapes them.
  window.history.replaceState(
    {},
    "",
    "/ui/diagnostics/firewall/log#field=d-s%3Ct&operator=%3D&value=%3Cb%3E%26",
  );
  serve();
  render(<DiagnosticsFwLog />);
  expect(await screen.findByText("dst is “&lt;b&gt;&amp;”")).toBeVisible();
  expect(window.location.hash).toBe("");
});

test("a hash without a field adds no filter", async () => {
  window.history.replaceState(
    {},
    "",
    "/ui/diagnostics/firewall/log#operator=%3D&value=x",
  );
  serve();
  render(<DiagnosticsFwLog />);
  expect(await screen.findByText("192.0.2.99:9")).toBeVisible();
  expect(screen.queryByRole("button", { name: "Remove filter" })).toBeNull();
});

test("the live view shows a record's details and looks its hosts up", async () => {
  const sent = serve();
  render(<DiagnosticsFwLog />);
  const block = (await screen.findByText("192.0.2.99:9")).closest("tr");
  if (!block) throw new Error("no row");
  await userEvent.click(
    within(block).getByRole("button", { name: "Detailed rule info" }),
  );
  const dialog = await screen.findByRole("dialog", {
    name: "Detailed rule info",
  });
  expect(within(dialog).getByRole("link", { name: BLOCK.rid })).toHaveAttribute(
    "href",
    `/ui/diagnostics/firewall/rule_lookup?rid=${BLOCK.rid}`,
  );
  expect(within(dialog).queryByText("__digest__")).toBeNull();
  await userEvent.click(within(dialog).getByRole("button", { name: "Close" }));

  await userEvent.click(screen.getByLabelText("Lookup hostnames"));
  expect((await screen.findAllByText("fw.lab:44012"))[0]).toBeVisible();
  expect(
    sent.some((request) => request.url.startsWith(`${API}dns/reverse_lookup`)),
  ).toBe(true);
});
