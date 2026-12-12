import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { Themed } from "../theme";
import { ActionBar } from "./ActionBar";

test("the bar holds its buttons and sticks to the bottom below md", () => {
  render(
    <Themed>
      <ActionBar>
        <button type="button">Save</button>
      </ActionBar>
    </Themed>,
  );
  const bar = screen
    .getByRole("button", { name: "Save" })
    .closest("[data-actionbar]");
  expect(bar).not.toBeNull();
  const css = [...document.querySelectorAll("style")]
    .map((style) => style.textContent)
    .join("\n");
  expect(css).toMatch(/max-width:\s*899\.95px\)\s*\{[^}]*position:\s*sticky/);
  expect(css).toMatch(/bottom:\s*0/);
});
