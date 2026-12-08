import { screen, within } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { recording } from "../../test/recorded";
import { renderWidget } from "../../test/widget";
import { Monit } from "./Monit";

afterEach(() => vi.unstubAllGlobals());

const PATH = "/api/monit/status/get/xml";
const recorded = JSON.parse(recording("monit_status_get_xml").body) as {
  status: { service: unknown[] };
};
const TRANSLATIONS = {
  title: "Monit Status",
  filesystem: "Filesystem",
  directory: "Directory",
  file: "File",
  process: "Process",
  host: "Host",
  system: "System",
  fifo: "FIFO",
  custom: "Custom",
  network: "Network",
  ok: "OK",
  failed: "Failed",
  type: "Type",
  unconfigured: "Monit is disabled or not configured.",
};

test("each service with its state and type", async () => {
  renderWidget(Monit, { [PATH]: recorded }, { translations: TRANSLATIONS });
  await screen.findByRole("link", { name: "RootFs" });
  const rows = screen.getAllByRole("row");
  expect(rows.map((row) => within(row).getByRole("link").textContent)).toEqual([
    "labgate.internal",
    "RootFs",
    "LabNet",
    "LabHost",
    "LabProcess",
  ]);
  const root = rows[1] as HTMLElement;
  expect(within(root).getByRole("link")).toHaveAttribute(
    "href",
    "/ui/monit/status",
  );
  expect(within(root).getByRole("img", { name: "OK" })).toHaveClass(
    "MuiSvgIcon-colorSuccess",
  );
  expect(within(root).getByRole("img", { name: "Filesystem" })).toBeTruthy();
  expect(
    within(rows[2] as HTMLElement).getByRole("img", { name: "Network" }),
  ).toBeTruthy();
});

test("a failed service is red", async () => {
  renderWidget(
    Monit,
    {
      [PATH]: {
        result: "ok",
        status: {
          service: [
            { "@attributes": { type: "3" }, name: "sshd", status: "512" },
          ],
        },
      },
    },
    { translations: TRANSLATIONS },
  );
  await screen.findByRole("link", { name: "sshd" });
  expect(screen.getByRole("img", { name: "Failed" })).toHaveClass(
    "MuiSvgIcon-colorError",
  );
});

test("one Monit service", async () => {
  renderWidget(
    Monit,
    {
      [PATH]: {
        result: "ok",
        status: {
          service: { "@attributes": { type: "5" }, name: "box", status: "0" },
        },
      },
    },
    { translations: TRANSLATIONS },
  );
  expect(await screen.findByRole("link", { name: "box" })).toBeVisible();
  expect(screen.getAllByRole("row")).toHaveLength(1);
});

test("Monit off links to its settings", async () => {
  renderWidget(
    Monit,
    { [PATH]: { result: "failed" } },
    { translations: TRANSLATIONS },
  );
  expect(
    await screen.findByRole("link", { name: TRANSLATIONS.unconfigured }),
  ).toHaveAttribute("href", "/ui/monit");
});
