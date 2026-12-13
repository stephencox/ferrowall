import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { mediaStyle } from "../test/phone";
import { SaveRow } from "./legacy_page";

test("the Save row sticks to the bottom below md, and only there", () => {
  render(
    <Table>
      <TableBody>
        <SaveRow busy={false} onSave={() => undefined} />
      </TableBody>
    </Table>,
  );
  const row = screen.getByRole("button", { name: "Save" }).closest("tr");
  expect(mediaStyle(row, "max-width:899.95px")).toContain("position: sticky");
  expect(mediaStyle(row, "min-width:900px")).not.toContain("sticky");
});
