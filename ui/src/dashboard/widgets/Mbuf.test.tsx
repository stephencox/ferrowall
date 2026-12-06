import { screen } from "@testing-library/react";
import { afterEach, expect, test, vi } from "vitest";
import { renderWidget, systemAnswer } from "../../test/widget";
import { Mbuf } from "./Mbuf";

afterEach(() => vi.unstubAllGlobals());

test("the clusters in use of the limit", async () => {
  renderWidget(
    Mbuf,
    { "/api/diagnostics/system/system_mbuf": systemAnswer("systemMbufAction") },
    { translations: { title: "Mbuf", used: "Used", free: "Free" } },
  );
  expect(await screen.findByText("0.30%")).toBeVisible();
  expect(screen.getByText("(762 / 250541)")).toBeVisible();
  expect(Mbuf.tickTimeout).toBe(60);
});
