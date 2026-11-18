import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { recordedForm, recording, stubFetch } from "../../test/recorded";
import { CoreTunables } from "./tunables";

const UUID = "00000000-0000-4000-8000-000000000001";

interface Row {
  uuid: string;
  tunable: string;
  value: string;
}

/** A stored tunable, a default whose value is set and one whose value is empty. */
function rows(): Row[] {
  const stored = (
    JSON.parse(recording("tunables_search_phrase").body) as { rows: Row[] }
  ).rows.map((row) => ({ ...row, uuid: UUID }));
  const defaults = (
    JSON.parse(recording("tunables_search").body) as { rows: Row[] }
  ).rows.filter((row) =>
    ["kern.coredump", "debug.kassert.warn_only"].includes(row.tunable),
  );
  return [...stored, ...defaults];
}

function serve() {
  return stubFetch(({ url }) => {
    const ok = (body: string) => new Response(body, { status: 200 });
    switch (url) {
      case "/ferrowall/forms/OPNsense/Core/tunable":
        return ok(JSON.stringify(recordedForm("OPNsense/Core/tunable")));
      case "/ferrowall/forms/OPNsense/Core/tunable/grid/tunable":
        return ok(
          JSON.stringify(recordedForm("OPNsense/Core/tunable", "grid")),
        );
      case "/api/core/tunables/search_item/":
        return ok(
          JSON.stringify({ rows: rows(), rowCount: 3, total: 3, current: 1 }),
        );
      case "/api/core/tunables/reset":
      case "/api/core/tunables/reconfigure":
        return ok('{"status":"ok"}');
      default:
        return new Response("", { status: 404 });
    }
  });
}

const rowOf = (text: string) => {
  const row = screen.getByText(text).closest("tr");
  if (!row) throw new Error(`no row for ${text}`);
  return within(row);
};

test("the tunables page lists defaults and stored values", async () => {
  serve();
  render(<CoreTunables />);
  expect(await screen.findByText("net.inet.ip.portrange.first")).toBeVisible();
  // tunable_type: w is a runtime tunable.
  expect(rowOf("kern.coredump").getByText("runtime")).toBeVisible();
  // tunable_value: an empty value shows the default.
  const warn = rowOf("debug.kassert.warn_only");
  expect(warn.getAllByText("1")).toHaveLength(2);
  // A stored tunable may be edited or deleted; a default only edited.
  const stored = rowOf("net.inet.ip.portrange.first");
  expect(stored.getByRole("button", { name: "Edit" })).toBeVisible();
  expect(stored.getByRole("button", { name: "Delete" })).toBeVisible();
  expect(stored.queryByRole("button", { name: "Clone" })).toBeNull();
  const fallback = rowOf("kern.coredump");
  expect(fallback.getByRole("button", { name: "Edit" })).toBeVisible();
  expect(fallback.queryByRole("button", { name: "Delete" })).toBeNull();
});

test("resetting asks first, then lists the tunables again", async () => {
  const sent = serve();
  render(<CoreTunables />);
  await screen.findByText("net.inet.ip.portrange.first");
  const searches = () =>
    sent.filter(({ url }) => url === "/api/core/tunables/search_item/").length;
  const before = searches();
  await userEvent.click(
    screen.getByRole("button", { name: "Reset all tunables to default" }),
  );
  const ask = await screen.findByRole("dialog", { name: "Tunable" });
  expect(ask).toHaveTextContent(
    "Are you sure you want to reset all tunables back to factory defaults?",
  );
  await userEvent.click(within(ask).getByRole("button", { name: "Yes" }));
  await waitFor(() =>
    expect(sent.map(({ url }) => url)).toContain("/api/core/tunables/reset"),
  );
  await waitFor(() => expect(searches()).toBe(before + 1));
});

test("apply reconfigures", async () => {
  const sent = serve();
  render(<CoreTunables />);
  await screen.findByText("net.inet.ip.portrange.first");
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(sent.map(({ url }) => url)).toContain(
      "/api/core/tunables/reconfigure",
    ),
  );
});
