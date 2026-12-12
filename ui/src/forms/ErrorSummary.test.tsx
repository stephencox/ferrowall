import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { Themed } from "../theme";
import { ErrorSummary } from "./ErrorSummary";

test("no errors, nothing shown", () => {
  const { container } = render(
    <Themed>
      <ErrorSummary errors={{}} labels={{}} />
    </Themed>,
  );
  expect(container.querySelector("[role=alert]")).toBeNull();
});

test("each failed field is listed by its label and focuses its input", async () => {
  render(
    <Themed>
      <input id="a.one" aria-label="one" />
      <input id="a.two" aria-label="two" />
      <ErrorSummary
        errors={{ "a.one": "bad", "a.two": ["worse"], "a.three": "x" }}
        labels={{ "a.one": "First", "a.two": "Second" }}
      />
    </Themed>,
  );
  expect(screen.getByRole("alert")).toHaveTextContent("Errors");
  await userEvent.click(screen.getByRole("button", { name: "Second" }));
  expect(document.getElementById("a.two")).toHaveFocus();
  expect(screen.getByRole("button", { name: "First" })).toBeVisible();
  // No label: the id.
  expect(screen.getByRole("button", { name: "a.three" })).toBeVisible();
});
