import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { recording } from "../test/recorded";
import { NetworkSelect, single, type SelectOptions } from "./NetworkSelect";

const options = JSON.parse(
  recording("firewall_nat_network_options").body,
) as SelectOptions;

test("the network picker offers aliases, networks and a typed value", async () => {
  const changed = vi.fn();
  render(
    <NetworkSelect
      options={options}
      value="lan"
      multiple={false}
      label="Source"
      onChange={changed}
    />,
  );
  const input = screen.getByRole("combobox", { name: "Source" });
  // The stored value shows by its label, as the stock picker shows it.
  expect(input).toHaveValue("LAN network");
  await userEvent.clear(input);
  await userEvent.click(input);
  expect(await screen.findByText("Aliases")).toBeInTheDocument();
  expect(screen.getByText("Networks")).toBeInTheDocument();
  expect(screen.getByRole("option", { name: "lab_hosts" })).toBeInTheDocument();
  expect(
    screen.getByRole("option", { name: "This Firewall" }),
  ).toBeInTheDocument();
  await userEvent.type(input, "192.0.2.7");
  expect(changed).toHaveBeenLastCalledWith("192.0.2.7");
});

test("a multiple pick keeps any and a typed value alone", () => {
  const listed = (value: string) => ["lan", "lab_hosts", "any"].includes(value);
  expect(single(["lan"], ["lan", "lab_hosts"], listed)).toEqual([
    "lan",
    "lab_hosts",
  ]);
  expect(single(["lan"], ["lan", "any"], listed)).toEqual(["any"]);
  expect(single(["any"], ["any", "lan"], listed)).toEqual(["lan"]);
  expect(single(["lan"], ["lan", "192.0.2.7"], listed)).toEqual(["192.0.2.7"]);
});

test("a typed address in a multiple pick is kept when the field is left", async () => {
  const changed = vi.fn();
  render(
    <>
      <NetworkSelect
        options={options}
        value="any"
        multiple
        label="Source"
        onChange={changed}
      />
      <button type="button">Save</button>
    </>,
  );
  const input = screen.getByRole("combobox", { name: "Source" });
  await userEvent.type(input, "192.0.2.5");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  // A typed value stands alone, as "Single host or Network" does.
  expect(changed).toHaveBeenLastCalledWith("192.0.2.5");
});

test("a known value typed in full is the value", async () => {
  const changed = vi.fn();
  render(
    <NetworkSelect
      options={options}
      value=""
      multiple={false}
      label="Source"
      onChange={changed}
    />,
  );
  await userEvent.type(
    screen.getByRole("combobox", { name: "Source" }),
    "lab_hosts",
  );
  expect(changed).toHaveBeenLastCalledWith("lab_hosts");
});
