import { render } from "@testing-library/react";
import { expect, test } from "vitest";
import { cardsOf, grids, phone } from "../../test/phone";
import { detail } from "./overview_cells";

test("on a phone a details object is one card under its keys", () => {
  phone();
  render(
    <div>
      {detail("stats", { packets: "12", errors: "0", flags: ["a", "b"] })}
    </div>,
  );
  const [list] = grids();
  expect(list?.querySelector("table")).toBeNull();
  const [card] = cardsOf(list);
  expect(cardsOf(list)).toHaveLength(1);
  expect(card).toHaveTextContent("errors: 0");
  expect(card).toHaveTextContent("packets: 12");
  expect(card).toHaveTextContent("a");
});

test("on a desktop a details object is a table of its keys", () => {
  render(<div>{detail("stats", { packets: "12", errors: "0" })}</div>);
  const [list] = grids();
  expect(list?.querySelectorAll("th")).toHaveLength(2);
  expect(list?.querySelectorAll("td")).toHaveLength(2);
});
