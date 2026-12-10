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
