import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { cardsOf, grids, phone } from "../test/phone";
import { stubFetch, type Sent } from "../test/recorded";
import { FirewallSchedule, FirewallScheduleEdit } from "./firewall_schedule";

const LIST = "/ferrowall/www/firewall_schedule.php";
const EDIT = "/ferrowall/www/firewall_schedule_edit.php";

interface Case {
  posted: [string, string][];
  savemsg: string | null;
}

const recorded = import.meta.glob<Case>(
  "../../../crates/ferrowall-api/testdata/legacy/schedule_*.json",
  { eager: true, import: "default" },
);

function stock(name: string): Case {
  const found =
    recorded[
      `../../../crates/ferrowall-api/testdata/legacy/schedule_${name}.json`
    ];
  if (!found) throw new Error(`no recording schedule_${name}`);
  return found;
}

const posts = (sent: Sent[], url: string) =>
  sent
    .filter((request) => request.method === "POST" && request.url === url)
    .map(
      (request) => JSON.parse(request.body ?? "{}") as Record<string, unknown>,
    );

/** December 2026 as the page lays it out: Tuesday the 1st, ISO weeks 49 to 53. */
function december() {
  type Cell = { id: string; day: number; toggle: string } | null;
  const weeks: Cell[][] = [];
  let row: Cell[] = [null];
  for (let day = 1; day <= 31; day++) {
    const weekday = (day % 7) + 1;
    const week = 49 + Math.floor(day / 7);
    const id = `w${String(week)}p${String(weekday)}`;
    row.push({ id, day, toggle: `${id}-m12d${String(day)}` });
    if (weekday === 7 || day === 31) {
      weeks.push(row);
      row = [];
    }
  }
  return { value: "12", label: "December_26", title: "December_2026", weeks };
}

const editPage = (overrides: Record<string, unknown> = {}) => ({
  id: null,
  in_use: false,
  pconfig: { name: null, descr: null },
  ranges: [],
  months: [december()],
  current_month: "12",
  ...overrides,
});

beforeEach(() =>
  window.history.replaceState({}, "", "/firewall_schedule_edit.php"),
);

test("the schedule editor builds ranges from days and times", async () => {
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(JSON.stringify(editPage()), { status: 200 })
      : new Response(
          JSON.stringify({
            result: "saved",
            location: "/firewall_schedule.php",
          }),
          { status: 200 },
        ),
  );
  render(<FirewallScheduleEdit />);
  // Christmas Eve and Christmas Day, then 8:15 to 17:30.
  await userEvent.click(await screen.findByRole("button", { name: "24" }));
  await userEvent.click(screen.getByRole("button", { name: "25" }));
  await userEvent.selectOptions(
    screen.getByRole("combobox", { name: "Start Time" }),
    "8",
  );
  await userEvent.selectOptions(
    screen.getByRole("combobox", { name: "Start Time minutes" }),
    "15",
  );
  await userEvent.selectOptions(
    screen.getByRole("combobox", { name: "Stop Time" }),
    "17",
  );
  await userEvent.selectOptions(
    screen.getByRole("combobox", { name: "Stop Time minutes" }),
    "30",
  );
  await userEvent.type(
    screen.getByRole("textbox", { name: "Time Range Description" }),
    "Christmas",
  );
  await userEvent.click(screen.getByRole("button", { name: "Add Time" }));
  expect(await screen.findByText("December 24-25")).toBeInTheDocument();
  // Every Saturday as a second range.
  await userEvent.click(screen.getByRole("button", { name: "Sat" }));
  await userEvent.click(screen.getByRole("button", { name: "Add Time" }));
  // The range's label beside the calendar's own header.
  await waitFor(() => expect(screen.getAllByText("Sat")).toHaveLength(2));
  await userEvent.type(
    screen.getByRole("textbox", { name: "Name" }),
    "lab_new",
  );
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posts(sent, EDIT)).toHaveLength(1));
  const body = posts(sent, EDIT)[0] ?? {};
  expect(body).toMatchObject({
    name: "lab_new",
    schedule0: "w52p4-m12d24,w52p5-m12d25,",
    starttime0: "8:15",
    stoptime0: "17:30",
    timedescr0: "Christmas",
    schedule1: "6",
    starttime1: "0:00",
    stoptime1: "23:59",
  });
  // The fields the stock form posts for a range, as the recording has them.
  for (const [key] of stock("new_two_ranges").posted.filter(([key]) =>
    /^(schedule|starttime|stoptime|timedescr)0$/.test(key),
  ))
    expect(key in body, key).toBe(true);
});

test("a range with no day asks for one, as the script alerts", async () => {
  stubFetch(() => new Response(JSON.stringify(editPage()), { status: 200 }));
  render(<FirewallScheduleEdit />);
  await userEvent.click(
    await screen.findByRole("button", { name: "Add Time" }),
  );
  expect(
    await screen.findByText(
      "You must select at least 1 day before adding time",
    ),
  ).toBeInTheDocument();
});

test("a schedule in use keeps its name", async () => {
  window.history.replaceState({}, "", "/firewall_schedule_edit.php?id=0");
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(
          JSON.stringify(
            editPage({
              id: 0,
              in_use: true,
              pconfig: { name: "lab_sched", descr: "Lab schedule" },
              ranges: [
                {
                  label: "Mon - Fri",
                  start: "8:00",
                  stop: "17:00",
                  descr: "Weekdays",
                  days: "1,2,3,4,5",
                },
              ],
            }),
          ),
          { status: 200 },
        )
      : new Response(
          JSON.stringify({
            result: "saved",
            location: "/firewall_schedule.php",
          }),
          { status: 200 },
        ),
  );
  render(<FirewallScheduleEdit />);
  expect(
    await screen.findByText(
      "This schedule is in use so the name may not be modified!",
    ),
  ).toBeInTheDocument();
  expect(
    screen.queryByRole("textbox", { name: "Name" }),
  ).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(posts(sent, EDIT)).toHaveLength(1));
  const body = posts(sent, EDIT)[0] ?? {};
  // As the stock form's hidden name and its listed range.
  const stockBody = Object.fromEntries(stock("edit_unchanged").posted);
  for (const key of [
    "name",
    "descr",
    "id",
    "schedule0",
    "starttime0",
    "stoptime0",
    "timedescr0",
  ])
    expect(body[key], key).toEqual(stockBody[key]);
});

test("the schedule list shows each range and refuses a delete as PHP does", async () => {
  window.history.replaceState({}, "", "/firewall_schedule.php");
  const refused = stock("delete_legacy_used").savemsg;
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(
          JSON.stringify({
            schedules: [
              {
                id: 0,
                name: "lab_dates",
                active: true,
                ranges: [
                  {
                    days: "December 24 - 26<br />January 1",
                    time: "0:00-23:59",
                    descr: "Holidays",
                  },
                ],
                descr: "<b>\"x\"&'y'</b>",
              },
            ],
          }),
          { status: 200 },
        )
      : new Response(
          JSON.stringify({ result: "unchanged", savemsg: refused }),
          { status: 200 },
        ),
  );
  render(<FirewallSchedule />);
  expect(await screen.findByText("December 24 - 26")).toBeInTheDocument();
  expect(screen.getByText("January 1")).toBeInTheDocument();
  expect(screen.getByText("<b>\"x\"&'y'</b>")).toBeInTheDocument();
  expect(
    screen.getByLabelText("Schedule is currently active"),
  ).toBeInTheDocument();
  const row = screen.getByText("lab_dates").closest("tr") as HTMLElement;
  await userEvent.click(within(row).getByRole("button", { name: "Delete" }));
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getByText("Do you really want to delete this schedule?"),
  ).toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("button", { name: "Yes" }));
  expect(await screen.findByText(refused ?? "")).toBeInTheDocument();
  // As the stock list's form posts its delete.
  expect(posts(sent, LIST)[0]).toEqual({ act: "del", id: "0" });
  expect(stock("delete_unused").posted.map(([key]) => key)).toEqual([
    "act",
    "id",
  ]);
});

test("on a phone the schedules are cards: a tap edits, Delete asks as a desktop does", async () => {
  phone();
  window.history.replaceState({}, "", "/firewall_schedule.php");
  const sent = stubFetch(({ method }) =>
    method === "GET"
      ? new Response(
          JSON.stringify({
            schedules: [
              {
                id: 3,
                name: "lab_dates",
                active: true,
                ranges: [
                  {
                    days: "December 24 - 26<br />January 1",
                    time: "0:00-23:59",
                    descr: "Holidays",
                  },
                  { days: "Mon", time: "8:00-9:00", descr: "Standup" },
                ],
                descr: "Lab",
              },
            ],
          }),
        )
      : new Response(JSON.stringify({ result: "unchanged", savemsg: null })),
  );
  render(<FirewallSchedule />);
  await screen.findByText("lab_dates");
  expect(document.querySelector("table")).toBeNull();
  const [card] = cardsOf(grids()[0]);
  if (!card) throw new Error("no card");
  // The ranges are readable lines, not a table inside the card.
  expect(card).toHaveTextContent("December 24 - 26");
  expect(card).toHaveTextContent("Standup");
  expect(
    within(card).getByLabelText("Schedule is currently active"),
  ).toBeInTheDocument();
  // The header's Add is kept above the cards.
  expect(screen.getByRole("link", { name: "Add" })).toHaveAttribute(
    "href",
    "/firewall_schedule_edit.php",
  );
  await userEvent.click(within(card).getByRole("button", { name: "Actions" }));
  expect(
    screen.getAllByRole("menuitem").map((item) => item.textContent),
  ).toEqual(["Edit", "Delete", "Clone"]);
  await userEvent.click(screen.getByRole("menuitem", { name: "Delete" }));
  const dialog = await screen.findByRole("dialog");
  expect(
    within(dialog).getByText("Do you really want to delete this schedule?"),
  ).toBeInTheDocument();
  await userEvent.click(within(dialog).getByRole("button", { name: "Yes" }));
  await waitFor(() =>
    expect(posts(sent, LIST)[0]).toEqual({ act: "del", id: "3" }),
  );
  // A tap on the card is the desktop's edit link.
  await userEvent.click(screen.getByText(/lab_dates/));
  expect(window.location.pathname + window.location.search).toBe(
    "/firewall_schedule_edit.php?id=3",
  );
});
