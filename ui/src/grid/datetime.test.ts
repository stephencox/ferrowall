import { expect, test } from "vitest";
import { dateTime, isoDateTime } from "./datetime";

test("isodatetime reads as moment's lll in the local zone", () => {
  // The test run's zone is the browser's: compare with the same date built locally.
  const local = new Date(2026, 10, 15, 21, 43, 27);
  expect(isoDateTime(local.toISOString())).toBe("Nov 15, 2026 9:43 PM");
  expect(isoDateTime(new Date(2026, 0, 2, 0, 5).toISOString())).toBe(
    "Jan 2, 2026 12:05 AM",
  );
  expect(isoDateTime("")).toBe("");
  expect(isoDateTime("nope")).toBe("Invalid date");
});

test("datetime reads seconds since the epoch as moment's lll", () => {
  const local = new Date(2026, 11, 3, 8, 32, 1);
  expect(dateTime(String(local.getTime() / 1000))).toBe("Dec 3, 2026 8:32 AM");
  expect(dateTime("")).toBe("");
  expect(dateTime("nope")).toBe("Invalid date");
});
