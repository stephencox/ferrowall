// The schedule editor's script (www/firewall_schedule_edit.php), ported as it runs: the
// calendar's cells (white, red for a chosen date, light coral for a weekday chosen for every
// week), the `daysSelected` text it keeps ("w<week>p<weekday>-m<month>d<day>," for a date,
// "w<week>p<weekday>," for a weekday header), and the ranges Add Time makes of them: their
// label and the `schedule<n>` text the page posts.

export type CellState = "white" | "red" | "lightcoral";

export interface Times {
  startHour: string;
  startMin: string;
  stopHour: string;
  stopMin: string;
}

export interface Calendar {
  cells: Map<string, CellState>;
  selected: string;
  /** The month select's value, when the script set it (an edited range's first month). */
  month?: string;
  time: Times;
}

export interface Range {
  label: string;
  start: string;
  stop: string;
  descr: string;
  days: string;
  counter: number;
}

/** `clearTime()`'s values. */
export const CLEARED_TIME: Times = {
  startHour: "0",
  startMin: "00",
  stopHour: "23",
  stopMin: "59",
};

/** Every cell white (`clearCalendar()`). */
function whiteCells(ids: Iterable<string>): Map<string, CellState> {
  return new Map([...ids].map((id): [string, CellState] => [id, "white"]));
}

/** A calendar with every cell white and nothing chosen (`clearCalendar()`). */
export function emptyCalendar(ids: Iterable<string>): Calendar {
  return {
    cells: whiteCells(ids),
    selected: "",
    time: { ...CLEARED_TIME },
  };
}

/** `parseInt()`: the leading integer, or NaN. */
const int = (text: string | undefined) => parseInt(text ?? "", 10);

/** `daytogglerepeating()`: a weekday in every week set (or cleared), its picks dropped. */
function toggleRepeating(
  state: Calendar,
  day: number,
  exists: boolean,
): Calendar {
  const cells = new Map(state.cells);
  let selected = state.selected;
  for (let week = 1; week <= 53; week++) {
    const id = `w${String(week)}p${String(day)}`;
    if (!cells.has(id)) continue;
    cells.set(id, exists ? "white" : "lightcoral");
    // The script's indexOf() also finds the id inside a longer one (w1p1 in w11p1).
    const at = selected.indexOf(id);
    if (at !== -1) {
      const end = selected.indexOf(",", at);
      selected = selected.replace(selected.substring(at, end + 1), "");
    }
  }
  return { ...state, cells, selected };
}

/** `daytoggle(id)`: a date (`…-m<month>d<day>`) or a weekday header (`w1p<weekday>`). */
export function dayToggle(state: Calendar, id: string): Calendar {
  const dash = id.search("-");
  const p = id.search("p");
  let week = int(id.substring(1, p));
  const repeat = dash === -1;
  const day = int(repeat ? id.substring(p + 1) : id.substring(p + 1, dash));
  let cell = repeat ? id : id.substring(0, dash);
  // The script looks for the weekday in the following weeks until a cell has it (it never
  // stops when none does; this stops after the year's last week).
  while (!state.cells.has(cell)) {
    week++;
    if (week > 54) return state;
    cell = `w${String(week)}p${String(day)}`;
  }
  const shown = state.cells.get(cell);
  if (shown === "red") {
    const cells = new Map(state.cells).set(cell, "white");
    return { ...state, cells, selected: state.selected.replace(`${id},`, "") };
  }
  if (shown === "lightcoral") return toggleRepeating(state, day, true);
  let next: Calendar;
  if (!repeat) {
    next = { ...state, cells: new Map(state.cells).set(cell, "red") };
  } else {
    const marked = {
      ...state,
      cells: new Map(state.cells).set(cell, "lightcoral"),
    };
    next = toggleRepeating(marked, day, false);
  }
  return { ...next, selected: `${next.selected}${id},` };
}

/** The first `schedule<n>` no row holds, as the script finds `schCounter`. */
export function firstFreeCounter(counters: number[]): number {
  for (let u = 0; u < 99; u++) if (!counters.includes(u)) return u;
  return 99;
}

/**
 * `addTimeRange()`: the chosen dates as one range and the chosen weekdays as another (both
 * under the same counter, as the script's one `schCounter` gives them), then the calendar,
 * the times and the description cleared.
 */
export function addTimeRange(
  state: Calendar,
  times: { start: string; stop: string; descr: string },
  counter: number,
  months: string[],
  days: string[],
): { rows: Range[]; state: Calendar } {
  const picks = state.selected.split(",").sort();
  let monthText = "";
  let dayText = "";
  let datesId = "";
  let weekdayText = "";
  let weekdaysId = "";
  let dates = false;
  let weekdays = false;
  for (const pick of picks) {
    if (pick === "") continue;
    const p = pick.search("p");
    const dash = pick.search("-");
    if (dash !== -1) {
      dates = true;
      const m = pick.search("m");
      const d = pick.search("d");
      monthText += `${String(int(pick.substring(m + 1, d)))},`;
      dayText += `${String(int(pick.substring(d + 1)))},`;
      datesId += `${pick},`;
    } else {
      weekdays = true;
      const day = int(pick.substring(p + 1));
      weekdayText += `${String(day)},`;
      weekdaysId += `${String(day)},`;
    }
  }
  const monthList = monthText.split(",");
  const dayList = dayText.split(",");
  let datesLabel = "";
  let first: number | undefined;
  let firstMonth = 0;
  let printed = false;
  for (let k = 0; k < monthList.length; k++) {
    if (monthList[k] === "") continue;
    if (first === undefined) {
      first = int(dayList[k]);
      firstMonth = int(monthList[k]);
    }
    let current = int(dayList[k]) + 1;
    const next = int(dayList[k + 1]);
    if (current !== next || monthList[k] !== monthList[k + 1]) {
      if (printed) datesLabel += ", ";
      current--;
      const name = months[firstMonth - 1] ?? "undefined";
      datesLabel +=
        current !== first
          ? `${name} ${String(first)}-${String(current)}`
          : `${name} ${String(current)}`;
      first = undefined;
      printed = true;
    }
  }
  const weekdayList = weekdayText.split(",").sort();
  let weekdaysLabel = "";
  let firstDay: number | undefined;
  printed = false;
  for (let k = 0; k < weekdayList.length; k++) {
    if (weekdayList[k] === "") continue;
    firstDay ??= int(weekdayList[k]);
    let current = int(weekdayList[k]) + 1;
    if (current !== int(weekdayList[k + 1])) {
      if (printed) weekdaysLabel += ", ";
      current--;
      const name = (day: number) => days[day - 1] ?? "undefined";
      weekdaysLabel +=
        current !== firstDay
          ? `${name(firstDay)} - ${name(current)}`
          : name(firstDay);
      firstDay = undefined;
      printed = true;
    }
  }
  const sortedWeekdays = weekdaysId
    .split(",")
    .sort()
    .filter((day) => day !== "")
    .join(",");
  const rows: Range[] = [];
  const row = (label: string, ids: string): Range => ({
    label,
    start: times.start,
    stop: times.stop,
    descr: times.descr,
    days: ids,
    counter,
  });
  if (dates) rows.push(row(datesLabel, datesId));
  if (weekdays) rows.push(row(weekdaysLabel, sortedWeekdays));
  const cells = whiteCells(state.cells.keys());
  return {
    rows,
    state: { cells, selected: "", time: { ...CLEARED_TIME } },
  };
}

/**
 * `editRow()`: the calendar cleared, then the range's times, its first month and its days
 * chosen again (a weekday from week 2, as the script toggles it).
 */
export function editRange(
  state: Calendar,
  range: { days: string; start: string; stop: string },
): Calendar {
  const [startHour = "", startMin = ""] = range.start.split(":");
  const [stopHour = "", stopMin = ""] = range.stop.split(":");
  let next: Calendar = {
    cells: whiteCells(state.cells.keys()),
    selected: "",
    time: { startHour, startMin, stopHour, stopMin },
  };
  const m = range.days.search("m");
  if (m !== -1) {
    next.month = range.days.substring(m).split("d")[0]?.slice(1);
  }
  for (const day of range.days.split(",")) {
    if (!day) continue;
    next = dayToggle(next, day.search("-") === -1 ? `w2p${day}` : day);
  }
  return next;
}
