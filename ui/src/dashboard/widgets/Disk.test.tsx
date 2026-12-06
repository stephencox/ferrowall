import { screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { renderWidget, systemAnswer } from "../../test/widget";
import { Disk } from "./Disk";

afterEach(() => vi.unstubAllGlobals());

const TRANSLATIONS = { title: "Disk", used: "Used", free: "Free" };
const answers = {
  "/api/diagnostics/system/system_disk": systemAnswer("systemDiskAction"),
};

test("narrow, the root file system's gauge", async () => {
  renderWidget(Disk, answers, { translations: TRANSLATIONS, w: 1 });
  expect(await screen.findByText("15%")).toBeVisible();
  expect(screen.getByText("2.9 GB / 20.5 GB")).toBeVisible();
  const titles = [...document.querySelectorAll("svg path title")].map(
    (title) => title.textContent,
  );
  expect(titles).toEqual(["Used: 15%", "Free: 85%"]);
  expect(Disk.tickTimeout).toBe(300);
});

test("three columns or wider, a bar per mount", async () => {
  renderWidget(Disk, answers, { translations: TRANSLATIONS, w: 3 });
  const root = await screen.findByRole("img", { name: "/ [ufs]" });
  expect(root.querySelector('[title="Used: 2.89 GB"]')).not.toBeNull();
  expect(root.querySelector('[title="Free: 17.63 GB"]')).not.toBeNull();
  expect(
    screen.getByRole("img", { name: "/boot/efi [msdosfs]" }),
  ).toBeVisible();
  expect(screen.queryByText("15%")).toBeNull();
});
