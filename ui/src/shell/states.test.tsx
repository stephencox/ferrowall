import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { Empty, Failure, Loading } from "./states";

test("Loading is announced", () => {
  render(<Loading />);
  expect(screen.getByRole("progressbar", { name: "Loading" })).toBeVisible();
});

test("Failure shows the message and retries", async () => {
  const onRetry = vi.fn();
  render(<Failure message="It broke" onRetry={onRetry} />);
  expect(screen.getByText("It broke")).toBeVisible();
  await userEvent.click(screen.getByRole("button", { name: "Retry" }));
  expect(onRetry).toHaveBeenCalledTimes(1);
});

test("Failure without onRetry has no button", () => {
  render(<Failure message="It broke" />);
  expect(screen.queryByRole("button")).toBeNull();
});

test("Empty says stock's words and offers the action", () => {
  render(<Empty action={<button type="button">Add</button>} />);
  expect(screen.getByText("No results found")).toBeVisible();
  expect(screen.getByRole("button", { name: "Add" })).toBeVisible();
});
