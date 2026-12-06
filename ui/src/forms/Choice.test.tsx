import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { Choice } from "./Choice";

test("a labelled select of its options tells the choice", async () => {
  const chosen = vi.fn();
  render(
    <Choice
      label="Granularity"
      value="0"
      options={[
        ["0", "1 minute"],
        ["1", "5 minutes"],
      ]}
      onChange={chosen}
    />,
  );
  const select = screen.getByRole("combobox", { name: "Granularity" });
  expect(select).toHaveValue("0");
  expect(
    within(select)
      .getAllByRole("option")
      .map((option) => option.textContent),
  ).toEqual(["1 minute", "5 minutes"]);
  await userEvent.selectOptions(select, "1");
  expect(chosen).toHaveBeenCalledWith("1");
});
