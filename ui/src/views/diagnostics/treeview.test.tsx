import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { cardsOf, grids, phone } from "../../test/phone";
import { diagnosticsAnswer, stubFetch } from "../../test/recorded";
import { DiagnosticsMemory } from "./treeview";

function serve() {
  return stubFetch(({ url }) =>
    url === "/api/diagnostics/system/memory"
      ? new Response(JSON.stringify(diagnosticsAnswer("memoryAction")), {
          status: 200,
        })
      : new Response("", { status: 404 }),
  );
}

test("the statistics tree shows every section", async () => {
  const sent = serve();
  render(<DiagnosticsMemory tab="" />);
  expect(await screen.findByRole("tab", { name: "Memory" })).toBeVisible();
  // Two top-level entries, so neither is opened: a value and a section.
  const tree = await screen.findByRole("tree");
  expect(within(tree).getByText("__version")).toBeVisible();
  expect(within(tree).getByText(": 2")).toBeVisible();
  expect(within(tree).queryByText("malloc-statistics")).toBeNull();
  await userEvent.click(within(tree).getByText("vmstat"));
  for (const section of ["malloc-statistics", "memory-zone-statistics"])
    expect(within(tree).getByText(section)).toBeVisible();
  // List items are named by their `name` when they have one.
  await userEvent.click(within(tree).getByText("memory-zone-statistics"));
  await userEvent.click(within(tree).getByText("zone"));
  expect(within(tree).getByText("kstack_cache")).toBeVisible();
  // The tab fetches again when clicked.
  await userEvent.click(screen.getByRole("tab", { name: "Memory" }));
  await waitFor(() => expect(sent).toHaveLength(2));
});

test("searching marks the matches and opens their sections", async () => {
  serve();
  render(<DiagnosticsMemory tab="" />);
  const tree = await screen.findByRole("tree");
  await userEvent.type(screen.getByPlaceholderText("search"), "kstack_c");
  const found = await within(tree).findByText(
    "kstack_cache",
    {},
    { timeout: 2000 },
  );
  expect(found.closest("[aria-selected]")).toHaveAttribute(
    "aria-selected",
    "true",
  );
});

test("a section opens as a table on double click", async () => {
  serve();
  render(<DiagnosticsMemory tab="" />);
  const tree = await screen.findByRole("tree");
  await userEvent.click(within(tree).getByText("vmstat"));
  await userEvent.click(within(tree).getByText("memory-zone-statistics"));
  await userEvent.dblClick(within(tree).getByText("zone"));
  const dialog = await screen.findByRole("dialog", {
    name: "vmstat.memory-zone-statistics.zone",
  });
  expect(dialog).not.toHaveClass("MuiDialog-paperFullScreen");
  expect(
    within(dialog).getByRole("columnheader", { name: "name" }),
  ).toBeVisible();
  expect(within(dialog).getByText("kstack_cache")).toBeVisible();
});

test("on a phone a section opens as cards", async () => {
  phone();
  serve();
  render(<DiagnosticsMemory tab="" />);
  const tree = await screen.findByRole("tree");
  await userEvent.click(within(tree).getByText("vmstat"));
  await userEvent.click(within(tree).getByText("memory-zone-statistics"));
  await userEvent.dblClick(within(tree).getByText("zone"));
  const dialog = await screen.findByRole("dialog", {
    name: "vmstat.memory-zone-statistics.zone",
  });
  expect(dialog).toHaveClass("MuiDialog-paperFullScreen");
  const [list] = grids(dialog);
  expect(list?.querySelector("table")).toBeNull();
  expect(cardsOf(list).length).toBeGreaterThan(0);
  expect(list).toHaveTextContent("kstack_cache");
});
