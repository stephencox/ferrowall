import { render, screen, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { TableWidget } from "./TableWidget";

test("a header on the left heads each row, several values as lines", () => {
  render(
    <TableWidget
      rows={[
        ["Name", "fw.lab"],
        ["Versions", ["OPNsense 26.7", "FreeBSD 15.1"]],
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
  render(<TableWidget header={["Mount", "Used"]} rows={[["/", "10%"]]} />);
  expect(
    screen.getAllByRole("columnheader").map((cell) => cell.textContent),
  ).toEqual(["Mount", "Used"]);
  expect(screen.getAllByRole("cell").map((cell) => cell.textContent)).toEqual([
    "/",
    "10%",
  ]);
});
