import { screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { renderWidget, systemAnswer } from "../../test/widget";
import { ThermalSensors } from "./ThermalSensors";

afterEach(() => vi.unstubAllGlobals());

const PATH = "/api/diagnostics/system/system_temperature";
const TRANSLATIONS = {
  title: "Thermal Sensors",
  help: "CPU thermal sensors often measure the same temperature for each CPU.",
  unconfigured: "Thermal sensors not available or not configured.",
};
const sensor = (seq: number, temperature: string) => ({
  device: `dev.cpu.${seq}.temperature`,
  device_seq: String(seq),
  temperature,
  type: "cpu",
  type_translated: "CPU",
});

const bar = (name: string) => screen.getByRole("meter", { name });

test("a bar per chosen sensor", async () => {
  renderWidget(
    ThermalSensors,
    { [PATH]: [sensor(0, "45.0"), sensor(1, "72.0"), sensor(2, "85.0")] },
    { translations: TRANSLATIONS },
  );
  await screen.findByRole("meter", { name: "CPU 0" });
  expect(bar("CPU 0")).toHaveAttribute("data-level", "ok");
  expect(bar("CPU 1")).toHaveAttribute("data-level", "warm");
  expect(bar("CPU 2")).toHaveAttribute("data-level", "hot");
  expect(within(bar("CPU 0")).getByText("45°C")).toBeVisible();
  expect(bar("CPU 0")).toHaveAttribute("aria-valuenow", "45");
  expect(bar("CPU 0")).toHaveAttribute(
    "title",
    "dev.cpu.0.temperature: 45.0°C / 113.0°F",
  );
  expect(screen.getByLabelText(TRANSLATIONS.help)).toBeInTheDocument();
  expect(ThermalSensors.optionsFrom).toBe(PATH);
});

test("a hot sensor reads its own temperature", async () => {
  renderWidget(
    ThermalSensors,
    { [PATH]: [sensor(0, "105.0")] },
    { translations: TRANSLATIONS },
  );
  const hot = await screen.findByRole("meter", { name: "CPU 0" });
  expect(within(hot).getByText("105°C")).toBeVisible();
  // The bar is full: clamped to 100.
  expect(hot).toHaveAttribute("aria-valuenow", "100");
});

test("no sensors links to the settings", async () => {
  renderWidget(
    ThermalSensors,
    { [PATH]: systemAnswer("systemTemperatureAction") },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.unconfigured }),
  ).toHaveAttribute("href", "/system_advanced_misc.php");
});

test("sensors that appear later are drawn", async () => {
  let sensors: unknown[] = [];
  const { redraw } = renderWidget(
    ThermalSensors,
    { [PATH]: () => sensors },
    { translations: TRANSLATIONS },
  );
  await screen.findByRole("link", { name: TRANSLATIONS.unconfigured });
  sensors = [sensor(0, "40.0"), sensor(1, "41.0")];
  redraw({ tick: 1 });
  expect(await screen.findByRole("meter", { name: "CPU 1" })).toBeVisible();
});

test("the chosen sensors only, all by default", async () => {
  expect(
    ThermalSensors.options?.(TRANSLATIONS, [sensor(0, "1"), sensor(1, "2")]),
  ).toEqual({
    sensors: {
      title: "Thermal Sensors",
      type: "select_multiple",
      options: [
        { value: "dev.cpu.0.temperature", label: "CPU 0" },
        { value: "dev.cpu.1.temperature", label: "CPU 1" },
      ],
      default: ["dev.cpu.0.temperature", "dev.cpu.1.temperature"],
    },
  });
  renderWidget(
    ThermalSensors,
    { [PATH]: [sensor(0, "40.0"), sensor(1, "41.0")] },
    {
      translations: TRANSLATIONS,
      config: { sensors: ["dev.cpu.1.temperature"] },
    },
  );
  await screen.findByRole("meter", { name: "CPU 1" });
  expect(screen.queryByRole("meter", { name: "CPU 0" })).toBeNull();
});
