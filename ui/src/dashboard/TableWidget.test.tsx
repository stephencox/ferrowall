import { render, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { TableWidget } from "./TableWidget";

test("a header on the left heads each row, several values as lines", () => {
  render(
    <TableWidget
      rows={[
        { key: "name", head: "Name", value: "fw.lab" },
        {
          key: "versions",
          head: "Versions",
          lines: { opnsense: "OPNsense 26.7", freebsd: "FreeBSD 15.1" },
        },
      ]}
    />,
  );
  const rows = screen.getAllByRole("row");
  expect(
    within(rows[0] as HTMLElement).getByRole("rowheader"),
  ).toHaveTextContent("Name");
  expect(within(rows[1] as HTMLElement).getByRole("cell")).toHaveTextContent(
    "OPNsense 26.7FreeBSD 15.1",
  );
});

test("headers on top, then the rows", () => {
  render(
    <TableWidget
      header={{ mount: "Mount", used: "Used" }}
      rows={[{ key: "/", cells: { mount: "/", used: "10%" } }]}
    />,
  );
  expect(
    screen.getAllByRole("columnheader").map((cell) => cell.textContent),
  ).toEqual(["Mount", "Used"]);
  expect(screen.getAllByRole("cell").map((cell) => cell.textContent)).toEqual([
    "/",
    "10%",
  ]);
});

test("a headerless row wraps a cell that doesn't fit onto the next line, as stock's flextable", () => {
  render(
    <TableWidget
      headerless
      rows={[
        {
          key: "lan",
          cells: { name: "HomeVPN", address: "192.168.100.1/24" },
        },
      ]}
    />,
  );
  const row = screen.getByRole("row");
  expect(row).toHaveStyle({ display: "flex", flexWrap: "wrap" });
  // Whole addresses: a cell breaks inside a word only when the word alone is too wide.
  for (const cell of within(row).getAllByRole("cell"))
    expect(cell).toHaveStyle({ flexGrow: "1", overflowWrap: "break-word" });
});
