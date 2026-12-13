import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { UnboundDnsbl } from "./dnsbl";
import { cardsOf, grids, phone } from "../../test/phone";
import { recording } from "../../test/recorded";
import { posted, serveUnbound } from "./testing";

test("the blocklist page's Apply posts service/dnsbl", async () => {
  const sent = serveUnbound({
    "/api/unbound/service/dnsbl": () => '{"status":"OK\\n\\n"}',
  });
  render(<UnboundDnsbl />);
  const table = await screen.findByRole("table");
  await within(table).findByText("lab_policy");
  await userEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(posted(sent, "/api/unbound/service/dnsbl")).toHaveLength(1),
  );
});

test("the Tester asks about each domain and lists one row per answer (26.7.11)", async () => {
  const sent = serveUnbound({
    "/api/unbound/diagnostics/test_blocklist": () =>
      recording("unbound_diag_test_several").body,
  });
  render(<UnboundDnsbl tab="blocklist_tester" />);
  const add = await screen.findByLabelText("Add");
  for (const domain of ["blocked.lab.internal", "ok.lab.internal"]) {
    await userEvent.type(add, domain);
    await userEvent.click(screen.getByRole("button", { name: "Add" }));
  }
  await userEvent.type(screen.getByLabelText("Source"), "192.0.2.5");
  await userEvent.click(screen.getByRole("button", { name: "Test" }));
  await waitFor(() =>
    expect(
      posted(sent, "/api/unbound/diagnostics/test_blocklist"),
    ).toHaveLength(1),
  );
  // The domains as one comma-separated word, the source as typed.
  const [request] = posted(sent, "/api/unbound/diagnostics/test_blocklist");
  expect(JSON.parse(request?.body ?? "{}")).toEqual({
    domain: "blocked.lab.internal,ok.lab.internal",
    src: "192.0.2.5",
  });
  const blocked = (
    await screen.findByText("blocked.lab.internal", {
      selector: "td",
    })
  ).closest("tr");
  if (!blocked) throw new Error("no row for blocked.lab.internal");
  for (const cell of ["OK", "Block", "Custom", "lab_policy", "0.0.0.0"])
    expect(within(blocked).getByText(cell)).toBeVisible();
  const passed = screen
    .getByText("lab-a.lab.internal", { selector: "td" })
    .closest("tr");
  if (!passed) throw new Error("no row for lab-a.lab.internal");
  expect(within(passed).getByText("Pass")).toBeVisible();
});

test("an empty answer keeps the rows shown", async () => {
  let answer = recording("unbound_diag_test_several").body;
  serveUnbound({
    "/api/unbound/diagnostics/test_blocklist": () => answer,
  });
  render(<UnboundDnsbl tab="blocklist_tester" />);
  await userEvent.type(await screen.findByLabelText("Add"), "x.lab.internal");
  await userEvent.click(screen.getByRole("button", { name: "Add" }));
  await userEvent.click(screen.getByRole("button", { name: "Test" }));
  expect(
    await screen.findByText("blocked.lab.internal", { selector: "td" }),
  ).toBeVisible();
  // dnsbl.volt replaces the rows only when the answer has some.
  answer = "[]";
  await userEvent.click(screen.getByRole("button", { name: "Test" }));
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Test" })).toBeEnabled(),
  );
  expect(
    screen.getByText("blocked.lab.internal", { selector: "td" }),
  ).toBeVisible();
});

test("on a phone the Tester's answers are cards", async () => {
  phone();
  serveUnbound({
    "/api/unbound/diagnostics/test_blocklist": () =>
      recording("unbound_diag_test_several").body,
  });
  render(<UnboundDnsbl tab="blocklist_tester" />);
  const add = await screen.findByLabelText("Add");
  for (const domain of ["blocked.lab.internal", "ok.lab.internal"]) {
    await userEvent.type(add, domain);
    await userEvent.click(screen.getByRole("button", { name: "Add" }));
  }
  await userEvent.click(screen.getByRole("button", { name: "Test" }));
  await screen.findByText("blocked.lab.internal", {
    selector: "[data-card] *",
  });
  const tester = grids().find((list) => list.textContent?.includes("0.0.0.0"));
  expect(tester?.querySelector("table")).toBeNull();
  expect(cardsOf(tester).length).toBeGreaterThan(1);
  expect(tester).toHaveTextContent("Rcode: ");
  expect(tester).toHaveTextContent("Priority: ");
});
