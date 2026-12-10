import { expect, test } from "vitest";
import { releaseOf } from "./version";

test("a version reads as its changelog release, as the stock page trims it", () => {
  expect(releaseOf("26.7.10p1")).toBe("26.7.10");
  expect(releaseOf("26.7_3")).toBe("26.7");
  // 26.7.10: a ".0" release is the release itself.
  expect(releaseOf("26.7.0")).toBe("26.7");
  // 26.7.11: a "-" no longer cuts.
  expect(releaseOf("26.1.0-amd64")).toBe("26.1-amd64");
});
