import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { stubFetch, type Sent } from "../test/recorded";
import { SystemAdvancedMisc } from "./system_advanced_misc";

const PAGE = "/ferrowall/www/system_advanced_misc.php";

const page = {
  pconfig: {
    powerd_enable: false,
    crypto_hardware: [],
    thermal_hardware: null,
    use_mfs_var: false,
    max_mfs_var: null,
    use_mfs_tmp: false,
    max_mfs_tmp: null,
    use_swap_file: false,
    powerd_ac_mode: "hadp",
    powerd_battery_mode: "hadp",
    powerd_normal_mode: "hadp",
    disablebeep: false,
  },
  crypto_modules: { qat: "Intel QuickAssist Technology" },
  thermal_modules: { coretemp: "Intel Core* CPU on-die thermal sensor" },
};

function serve(saved: unknown) {
  return stubFetch(({ url, method }) => {
    if (url === PAGE && method === "GET")
      return new Response(JSON.stringify(page), { status: 200 });
    if (url === PAGE && method === "POST")
      return new Response(JSON.stringify(saved), { status: 200 });
    return new Response("", { status: 404 });
  });
}

const posted = (sent: Sent[]) =>
  JSON.parse(
    sent.find(({ url, method }) => url === PAGE && method === "POST")?.body ??
      "{}",
  ) as Record<string, unknown>;

test("the miscellaneous page shows the modules this system has and saves", async () => {
  const sent = serve({
    result: "saved",
    savemsg: "The changes have been applied successfully.",
    failed_steps: [],
  });
  render(<SystemAdvancedMisc />);
  expect(
    await screen.findByRole("option", {
      name: "Intel QuickAssist Technology (qat)",
    }),
  ).toBeInTheDocument();
  expect(screen.getByText("None")).toBeVisible();
  expect(screen.getByLabelText("Thermal Sensors")).toHaveValue("");
  expect(screen.getByLabelText("On AC Power Mode")).toHaveValue("hadp");
  await userEvent.selectOptions(
    screen.getByLabelText("Thermal Sensors"),
    "coretemp",
  );
  await userEvent.click(screen.getByLabelText("Use PowerD"));
  await userEvent.type(screen.getByLabelText("/var/log RAM usage"), "25");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(
    await screen.findByText("The changes have been applied successfully."),
  ).toBeVisible();
  expect(posted(sent)).toEqual({
    thermal_hardware: "coretemp",
    powerd_enable: "yes",
    powerd_ac_mode: "hadp",
    powerd_battery_mode: "hadp",
    powerd_normal_mode: "hadp",
    max_mfs_var: "25",
    max_mfs_tmp: "",
  });
});

test("the miscellaneous page shows phps messages", async () => {
  serve({
    result: "failed",
    input_errors: [
      "Memory usage percentage out of bounds.",
      "Please select a valid Thermal Hardware Sensor.",
    ],
  });
  render(<SystemAdvancedMisc />);
  await screen.findByLabelText("Thermal Sensors");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  const alert = await screen.findByRole("alert");
  await waitFor(() =>
    expect(
      within(alert)
        .getAllByRole("listitem")
        .map((item) => item.textContent),
    ).toEqual([
      "Memory usage percentage out of bounds.",
      "Please select a valid Thermal Hardware Sensor.",
    ]),
  );
});
