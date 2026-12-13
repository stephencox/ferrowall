import { describe, expect, test } from "vitest";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_HEAD,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
} from "./stack";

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

  test("a table and its groups are blocks below md, full width", () => {
    expect(STACKED_TABLE).toMatchObject({
      display: { xs: "block", md: "table" },
      width: "100%",
    });
    expect(STACKED_HEAD).toMatchObject({
      display: { xs: "block", md: "table-header-group" },
    });
    expect(STACKED_BODY).toMatchObject({
      display: { xs: "block", md: "table-row-group" },
    });
  });

  test("a stacked cell takes its content's height below md, the theme's 36 from md", () => {
    expect(STACKED_CELL).toMatchObject({ height: { xs: "auto", md: 36 } });
    expect(stackedLabel("22%")).toMatchObject({
      height: { xs: "auto", md: 36 },
    });
  });
});
