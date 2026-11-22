import { expect, test } from "vitest";
import {
  addTimeRange,
  dayToggle,
  editRange,
  emptyCalendar,
  firstFreeCounter,
  type Calendar,
} from "./schedule_calendar";

const MONTHS = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];
const DAYS = ["Mon", "Tues", "Wed", "Thur", "Fri", "Sat", "Sun"];

/** The page's cells the tests click: a few of December's and January's. */
function calendar(): Calendar {
  // Only which cells exist matters to the script.
  return emptyCalendar([
    "w52p4",
    "w52p5",
    "w52p6",
    "w1p1",
    "w1p2",
    "w1p3",
    "w1p6",
    "w2p1",
    "w2p3",
    "w3p1",
  ]);
}

const times = { start: "8:00", stop: "17:00", descr: "" };

test("a single date becomes its month and day", () => {
  let state = calendar();
  state = dayToggle(state, "w52p4-m12d24");
  expect(state.cells.get("w52p4")).toBe("red");
  const { rows, state: cleared } = addTimeRange(state, times, 0, MONTHS, DAYS);
  expect(rows).toEqual([
    {
      label: "December 24",
      start: "8:00",
      stop: "17:00",
      descr: "",
      days: "w52p4-m12d24,",
      counter: 0,
    },
  ]);
  // The calendar is cleared for the next range.
  expect(cleared.selected).toBe("");
  expect(cleared.cells.get("w52p4")).toBe("white");
});

test("consecutive dates join into a run, as the script writes it", () => {
  let state = calendar();
  for (const day of ["w52p4-m12d24", "w52p5-m12d25", "w52p6-m12d26"])
    state = dayToggle(state, day);
  const { rows } = addTimeRange(state, times, 3, MONTHS, DAYS);
  expect(rows[0]?.label).toBe("December 24-26");
  expect(rows[0]?.counter).toBe(3);
});

test("a weekday header marks the weekday in every week", () => {
  let state = calendar();
  // Week 1 has a Monday cell: the header's id is the one selected.
  state = dayToggle(state, "w1p1");
  expect(state.selected).toBe("w1p1,");
  expect(state.cells.get("w2p1")).toBe("lightcoral");
  state = dayToggle(state, "w1p2");
  state = dayToggle(state, "w1p3");
  const { rows } = addTimeRange(state, times, 0, MONTHS, DAYS);
  expect(rows).toHaveLength(1);
  expect(rows[0]?.label).toBe("Mon - Wed");
  expect(rows[0]?.days).toBe("1,2,3");
});

test("clicking a selected date again leaves it out", () => {
  let state = calendar();
  state = dayToggle(state, "w52p4-m12d24");
  state = dayToggle(state, "w52p4-m12d24");
  expect(state.selected).toBe("");
  expect(state.cells.get("w52p4")).toBe("white");
});

test("dates and weekdays together make two ranges", () => {
  let state = calendar();
  state = dayToggle(state, "w52p4-m12d24");
  state = dayToggle(state, "w1p6");
  const { rows } = addTimeRange(state, times, 2, MONTHS, DAYS);
  expect(rows.map((row) => [row.label, row.days])).toEqual([
    ["December 24", "w52p4-m12d24,"],
    ["Sat", "6"],
  ]);
  // Both take the script's one counter.
  expect(rows.map((row) => row.counter)).toEqual([2, 2]);
});

test("an edited range is put back on the calendar", () => {
  const state = editRange(calendar(), {
    days: "w52p4-m12d24,w52p5-m12d25",
    start: "9:15",
    stop: "10:30",
  });
  expect(state.selected).toBe("w52p4-m12d24,w52p5-m12d25,");
  expect(state.cells.get("w52p5")).toBe("red");
  expect(state.month).toBe("12");
  expect(state.time).toEqual({
    startHour: "9",
    startMin: "15",
    stopHour: "10",
    stopMin: "30",
  });
  // A weekday range is toggled from week 2, as the script toggles it.
  const weekdays = editRange(calendar(), {
    days: "1,3",
    start: "8:00",
    stop: "9:00",
  });
  expect(weekdays.selected).toBe("w2p1,w2p3,");
});

test("a new range takes the first counter no range holds", () => {
  expect(firstFreeCounter([0, 1, 3])).toBe(2);
  expect(firstFreeCounter([])).toBe(0);
});
