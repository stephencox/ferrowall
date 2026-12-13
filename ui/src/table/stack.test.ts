import { describe, expect, test } from "vitest";
import { STACKED_CELL, STACKED_ROW, stackedLabel } from "./stack";

describe("stack", () => {
  test("a row is a block below md and a table row from md", () => {
    expect(STACKED_ROW).toMatchObject({
      display: { xs: "block", md: "table-row" },
    });
  });

  test("a cell is a block below md, as wide as its row", () => {
    expect(STACKED_CELL).toMatchObject({
      display: { xs: "block", md: "table-cell" },
      width: { xs: "auto" },
    });
  });

  test("a label keeps the page's desktop width from md", () => {
    expect(stackedLabel("22%")).toMatchObject({
      display: { xs: "block", md: "table-cell" },
      width: { xs: "auto", md: "22%" },
    });
  });

  test("a label has no bottom border below md", () => {
    expect(stackedLabel("22%")).toMatchObject({
      "@media (max-width:899.95px)": { borderBottom: "none" },
    });
  });
});
