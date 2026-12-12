import { describe, expect, test } from "vitest";
import type { GridColumn } from "../forms/types";
import { cardLayout } from "./cards";

function column(id: string, formatter?: string): GridColumn {
  return {
    "column-id": id,
    label: id,
    type: "string",
    visible: "true",
    sortable: "true",
    identifier: "false",
    ...(formatter ? { formatter } : {}),
  };
}

const ids = (columns: (GridColumn | undefined)[]) =>
  columns.map((found) => found?.["column-id"]);

describe("a card's layout", () => {
  test("the title is the description when there is one", () => {
    const layout = cardLayout([
      column("enabled", "rowtoggle"),
      column("name"),
      column("description"),
    ]);
    expect(layout.title?.["column-id"]).toBe("description");
  });

  test("else the title is the first plain column", () => {
    const layout = cardLayout([
      column("enabled", "rowtoggle"),
      column("source", "alias"),
      column("name"),
      column("port"),
    ]);
    expect(layout.title?.["column-id"]).toBe("name");
  });

  test("with only formatted columns the title is the first that is not an icon", () => {
    const layout = cardLayout([
      column("status", "statusled"),
      column("bytes", "bytes"),
    ]);
    expect(layout.title?.["column-id"]).toBe("bytes");
    expect(cardLayout([column("status", "statusled")]).title).toBeUndefined();
  });

  test("the status is a rowtoggle, else a statusled, else a boolean column", () => {
    expect(
      cardLayout([
        column("on", "boolean"),
        column("led", "statusled"),
        column("enabled", "rowtoggle"),
      ]).status?.["column-id"],
    ).toBe("enabled");
    expect(
      cardLayout([column("on", "boolean"), column("led", "statusled")])
        .status?.["column-id"],
    ).toBe("led");
    expect(cardLayout([column("on", "boolean")]).status?.["column-id"]).toBe(
      "on",
    );
    expect(cardLayout([column("name")]).status).toBeUndefined();
  });

  test("the rest is the other columns in order, without commands, title and status", () => {
    const layout = cardLayout([
      column("enabled", "rowtoggle"),
      column("source"),
      column("description"),
      column("port"),
      column("commands", "commands"),
      column("on", "boolean"),
    ]);
    expect(ids(layout.rest)).toEqual(["source", "port", "on"]);
  });

  test("the page's pick wins over the rules", () => {
    const layout = cardLayout(
      [
        column("enabled", "rowtoggle"),
        column("name"),
        column("description"),
        column("on", "boolean"),
      ],
      { title: "name", status: "on" },
    );
    expect(layout.title?.["column-id"]).toBe("name");
    expect(layout.status?.["column-id"]).toBe("on");
    expect(ids(layout.rest)).toEqual(["enabled", "description"]);
  });

  test("a pick that names no shown column is ignored", () => {
    const layout = cardLayout(
      [column("enabled", "rowtoggle"), column("description")],
      { title: "nothing", status: "missing" },
    );
    expect(layout.title?.["column-id"]).toBe("description");
    expect(layout.status?.["column-id"]).toBe("enabled");
  });
});
