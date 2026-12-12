import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { MultiChoice } from "./MultiChoice";
import type { Option } from "./types";

const interfaces: Option[] = [
  { value: "lan", label: "LAN", optgroup: "" },
  { value: "wan", label: "WAN", optgroup: "" },
  { value: "opt1", label: "DMZ", optgroup: "" },
];

const pick = (value: string[], options = interfaces, onChange = vi.fn()) => {
  const view = render(
    <MultiChoice
      id="rule.interface"
      label="Interface"
      options={options}
      value={value}
      placeholder="Nothing selected"
      onChange={onChange}
    />,
  );
  const native =
    view.container.querySelector<HTMLSelectElement>("select[multiple]");
  return { ...view, native, onChange };
};

const selected = (select: HTMLSelectElement | null) =>
  [...(select?.selectedOptions ?? [])].map((option) => option.value);

test("closed, it shows the chosen labels as stock's selectpicker does", () => {
  const { unmount } = pick(["lan", "wan"]);
  expect(screen.getByRole("button", { name: /Interface/ })).toHaveTextContent(
    "LAN, WAN",
  );
  unmount();
  pick([]);
  expect(screen.getByRole("button", { name: /Interface/ })).toHaveTextContent(
    "Nothing selected",
  );
});

test("it keeps a laid-out native select the parity tool reads", () => {
  const { native } = pick(["lan", "opt1"]);
  expect(native).not.toBeNull();
  expect(native).toHaveAttribute("id", "rule.interface");
  expect(selected(native)).toEqual(["lan", "opt1"]);
  expect(native).not.toHaveAttribute("hidden");
  expect(native?.style.display).not.toBe("none");
  expect(getComputedStyle(native as HTMLSelectElement).display).not.toBe(
    "none",
  );
  // The clip pattern: laid out at 1x1, so it has client rects.
  expect(getComputedStyle(native as HTMLSelectElement).position).toBe(
    "absolute",
  );
  expect(native).toHaveAttribute("tabindex", "-1");
  expect(native).toHaveAttribute("aria-hidden", "true");
});

test("focusing the native select hands focus to the button", () => {
  const { native } = pick(["lan"]);
  native?.focus();
  expect(screen.getByRole("button", { name: /Interface/ })).toHaveFocus();
});

test("the open list is a dialog of checkboxes in a group named by the field", async () => {
  const { onChange } = pick(["lan"]);
  const button = screen.getByRole("button", { name: /Interface/ });
  expect(button).toHaveAttribute("aria-haspopup", "dialog");
  await userEvent.click(button);
  expect(screen.getByRole("dialog", { name: "Interface" })).toBeVisible();
  const list = screen.getByRole("group", { name: "Interface" });
  expect(screen.queryByRole("listbox")).toBeNull();
  const boxes = within(list).getAllByRole("checkbox");
  expect(boxes).toHaveLength(3);
  expect(within(list).getByRole("checkbox", { name: "LAN" })).toBeChecked();
  expect(within(list).getByRole("checkbox", { name: "WAN" })).not.toBeChecked();
  await userEvent.click(within(list).getByRole("checkbox", { name: "WAN" }));
  expect(onChange).toHaveBeenLastCalledWith(["lan", "wan"]);
});

test("the button opens on Enter and Space, Escape closes the list", async () => {
  pick([]);
  const button = screen.getByRole("button", { name: /Interface/ });
  button.focus();
  await userEvent.keyboard("{Enter}");
  expect(screen.getByRole("group", { name: "Interface" })).toBeVisible();
  await userEvent.keyboard("{Escape}");
  await vi.waitFor(() => expect(screen.queryByRole("group")).toBeNull());
  button.focus();
  await userEvent.keyboard(" ");
  expect(screen.getByRole("group", { name: "Interface" })).toBeVisible();
});

test("Select All and Clear All", async () => {
  const { onChange } = pick(["wan"]);
  await userEvent.click(screen.getByRole("button", { name: /Interface/ }));
  const list = screen.getByRole("group", { name: "Interface" });
  await userEvent.click(
    within(list).getByRole("button", { name: "Select All" }),
  );
  expect(onChange).toHaveBeenLastCalledWith(["lan", "wan", "opt1"]);
  await userEvent.click(
    within(list).getByRole("button", { name: "Clear All" }),
  );
  expect(onChange).toHaveBeenLastCalledWith([]);
});

test("optgroups show as headings", async () => {
  const grouped: Option[] = [
    { value: "lan", label: "LAN", optgroup: "Interfaces" },
    { value: "wan", label: "WAN", optgroup: "Interfaces" },
    { value: "web", label: "web_hosts", optgroup: "Aliases" },
  ];
  const { native } = pick([], grouped);
  expect(native?.querySelector('optgroup[label="Interfaces"]')).not.toBeNull();
  await userEvent.click(screen.getByRole("button", { name: /Interface/ }));
  const list = screen.getByRole("group", { name: "Interface" });
  expect(within(list).getByText("Interfaces")).toBeVisible();
  expect(within(list).getByText("Aliases")).toBeVisible();
});

test("values not among the options are kept and shown", async () => {
  const lan = { value: "lan", label: "LAN", optgroup: "" };
  const { native, onChange, unmount } = pick(["lan", "10.0.0.0/8"], [lan]);
  expect(screen.getByRole("button", { name: /Interface/ })).toHaveTextContent(
    "LAN, 10.0.0.0/8",
  );
  expect(selected(native)).toEqual(["lan", "10.0.0.0/8"]);
  unmount();
  // Ticking another option keeps the free value; it is listed, so it can be unticked.
  const more = pick(["lan", "10.0.0.0/8"]);
  await userEvent.click(screen.getByRole("button", { name: /Interface/ }));
  const list = screen.getByRole("group", { name: "Interface" });
  await userEvent.click(within(list).getByRole("checkbox", { name: "WAN" }));
  expect(more.onChange).toHaveBeenLastCalledWith(["lan", "wan", "10.0.0.0/8"]);
  await userEvent.click(
    within(list).getByRole("checkbox", { name: "10.0.0.0/8" }),
  );
  expect(more.onChange).toHaveBeenLastCalledWith(["lan"]);
  expect(onChange).not.toHaveBeenCalled();
});

test("an error marks the field, not the options in the list", async () => {
  render(
    <MultiChoice
      id="rule.interface"
      label="Interface"
      options={interfaces}
      value={[]}
      placeholder="Nothing selected"
      error
      onChange={() => undefined}
    />,
  );
  const button = screen.getByRole("button", { name: /Interface/ });
  expect(button).toHaveAttribute("aria-invalid", "true");
  await userEvent.click(button);
  const lan = within(
    screen.getByRole("group", { name: "Interface" }),
  ).getByText("LAN");
  expect(lan.closest("label")).not.toHaveClass("Mui-error");
});

test("the open list has a search, focused, that narrows the options by label or value", async () => {
  const grouped: Option[] = [
    { value: "lan", label: "LAN", optgroup: "Interfaces" },
    { value: "wan", label: "WAN", optgroup: "Interfaces" },
    { value: "web", label: "web_hosts", optgroup: "Aliases" },
  ];
  pick([], grouped);
  await userEvent.click(screen.getByRole("button", { name: /Interface/ }));
  const list = screen.getByRole("group", { name: "Interface" });
  const search = within(list).getByRole("searchbox", { name: "Search" });
  expect(search).toHaveFocus();
  await userEvent.type(search, "La");
  expect(
    within(list)
      .getAllByRole("checkbox")
      .map((box) => box.closest("label")?.textContent),
  ).toEqual(["LAN"]);
  // A group with no row left is hidden.
  expect(within(list).queryByText("Aliases")).toBeNull();
  await userEvent.clear(search);
  await userEvent.type(search, "WEB");
  expect(
    within(list).getByRole("checkbox", { name: "web_hosts" }),
  ).toBeInTheDocument();
  expect(within(list).queryByText("Interfaces")).toBeNull();
});

test("Select All picks the options the search shows, keeping those already picked", async () => {
  const { onChange } = pick(["opt1"]);
  await userEvent.click(screen.getByRole("button", { name: /Interface/ }));
  const list = screen.getByRole("group", { name: "Interface" });
  await userEvent.type(
    within(list).getByRole("searchbox", { name: "Search" }),
    "an",
  );
  await userEvent.click(
    within(list).getByRole("button", { name: "Select All" }),
  );
  expect(onChange).toHaveBeenLastCalledWith(["lan", "wan", "opt1"]);
  await userEvent.click(
    within(list).getByRole("button", { name: "Clear All" }),
  );
  expect(onChange).toHaveBeenLastCalledWith([]);
});

test("values not among the options are searched too", async () => {
  pick(["10.0.0.0/8"]);
  await userEvent.click(screen.getByRole("button", { name: /Interface/ }));
  const list = screen.getByRole("group", { name: "Interface" });
  expect(
    within(list).getByRole("checkbox", { name: "10.0.0.0/8" }),
  ).toBeChecked();
  await userEvent.type(
    within(list).getByRole("searchbox", { name: "Search" }),
    "10.",
  );
  expect(
    within(list)
      .getAllByRole("checkbox")
      .map((box) => box.closest("label")?.textContent),
  ).toEqual(["10.0.0.0/8"]);
});

const tokens = (value: string[], onChange = vi.fn()) => {
  const view = render(
    <MultiChoice
      id="alias.content"
      label="Content"
      options={interfaces}
      value={value}
      placeholder="Nothing selected"
      tokenize
      onChange={onChange}
    />,
  );
  return { ...view, onChange };
};

test("a tokenize field shows a chip per value and no toggle button", () => {
  const { container } = tokens(["lan", "10.0.0.0/8"]);
  const field = screen.getByRole("combobox", { name: "Content" });
  const chips = field.querySelectorAll(".MuiChip-label");
  expect([...chips].map((chip) => chip.textContent)).toEqual([
    "LAN",
    "10.0.0.0/8",
  ]);
  expect(container.querySelector("button")).toBeNull();
  expect(
    [...(container.querySelector("select")?.selectedOptions ?? [])].map(
      (option) => option.value,
    ),
  ).toEqual(["lan", "10.0.0.0/8"]);
});

test("deleting a chip removes its value", async () => {
  const { onChange } = tokens(["lan", "10.0.0.0/8"]);
  const lan = within(screen.getByRole("combobox", { name: "Content" }))
    .getByText("LAN")
    .closest(".MuiChip-root");
  const remove = lan?.querySelector(".MuiChip-deleteIcon");
  if (!remove) throw new Error("no delete");
  await userEvent.click(remove);
  expect(onChange).toHaveBeenLastCalledWith(["10.0.0.0/8"]);
  // Deleting doesn't open the list.
  expect(screen.queryByRole("group")).toBeNull();
});

test("a tokenize field still picks from its options", async () => {
  const { onChange } = tokens(["lan", "10.0.0.0/8"]);
  const field = screen.getByRole("combobox", { name: "Content" });
  expect(field).toHaveAttribute("aria-haspopup", "dialog");
  field.focus();
  await userEvent.keyboard("{Enter}");
  const list = screen.getByRole("group", { name: "Content" });
  await userEvent.click(within(list).getByRole("checkbox", { name: "WAN" }));
  expect(onChange).toHaveBeenLastCalledWith(["lan", "wan", "10.0.0.0/8"]);
  await userEvent.keyboard("{Escape}");
  await vi.waitFor(() => expect(screen.queryByRole("group")).toBeNull());
  await userEvent.click(within(field).getByText("LAN"));
  expect(screen.getByRole("group", { name: "Content" })).toBeVisible();
});

test("an empty tokenize field shows its placeholder", () => {
  tokens([]);
  expect(screen.getByRole("combobox", { name: "Content" })).toHaveTextContent(
    "Nothing selected",
  );
});
