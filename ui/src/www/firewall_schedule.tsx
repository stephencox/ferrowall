// www/firewall_schedule.php and www/firewall_schedule_edit.php: Firewall: Settings:
// Schedules, over /ferrowall/www/. The list: each schedule with its clock while it is active,
// its ranges as the page describes them, edit, delete (refused with the page's message while
// a legacy rule uses it) and clone. The editor: the name (read-only while a rule uses the
// schedule being edited), the description, the page's month calendar and time selects, and
// the configured ranges, which Add Time, edit and remove change as the stock script does
// (schedule_calendar.ts). Its alerts are shown on the page.
import AccessTimeIcon from "@mui/icons-material/AccessTime";
import AddIcon from "@mui/icons-material/Add";
import ContentCopyIcon from "@mui/icons-material/ContentCopy";
import DeleteIcon from "@mui/icons-material/Delete";
import EditIcon from "@mui/icons-material/Edit";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import ButtonBase from "@mui/material/ButtonBase";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import NativeSelect from "@mui/material/NativeSelect";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import { useTheme } from "@mui/material/styles";
import useMediaQuery from "@mui/material/useMediaQuery";
import { Fragment, useCallback, useEffect, useState } from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { navigate } from "../navigation";
import type { Answer } from "./firewall_scrub";
import { InputErrors } from "./InputErrors";
import { Row } from "./interfaces/common";
import { Confirm, PageLink } from "./links";
import {
  addTimeRange,
  CLEARED_TIME,
  dayToggle,
  editRange,
  emptyCalendar,
  firstFreeCounter,
  type Calendar,
  type Range,
} from "./schedule_calendar";
import { type ListColumn, ListTable } from "../table/ListTable";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
} from "../table/stack";

const LIST = "/ferrowall/www/firewall_schedule.php";
const EDIT = "/ferrowall/www/firewall_schedule_edit.php";
const LIST_PAGE = "/firewall_schedule.php";
const EDIT_PAGE = "/firewall_schedule_edit.php";

interface ScheduleRow {
  id: number;
  name: string;
  active: boolean;
  ranges: { days: string; time: string; descr: string }[];
  descr: string;
}

/** A text the page writes with `<br />` between its lines. */
function Lines({ text }: { text: string }) {
  return (
    <>
      {text.split(/<br\s*\/?>/).map((line, at) => (
        <Fragment key={`${String(at)}:${line}`}>
          {at > 0 && <br />}
          <span>{line}</span>
        </Fragment>
      ))}
    </>
  );
}

/** A schedule's time ranges: the page's nested table on a desktop, and a phone's card has
 * them as lines (a table inside a card would scroll sideways). */
function Ranges({ ranges }: { ranges: ScheduleRow["ranges"] }) {
  const phone = !useMediaQuery(useTheme().breakpoints.up("sm"), {
    defaultMatches: true,
    noSsr: true,
  });
  if (phone)
    return (
      <>
        {ranges.map((range, at) => (
          <Box
            key={`${String(at)}:${range.days}`}
            sx={{ mt: at > 0 ? 0.5 : 0 }}
          >
            <Lines text={range.days} /> {range.time} {range.descr}
          </Box>
        ))}
      </>
    );
  return (
    <Table size="small">
      <TableBody>
        {ranges.map((range, at) => (
          <TableRow key={`${String(at)}:${range.days}`}>
            <TableCell>
              <Lines text={range.days} />
            </TableCell>
            <TableCell>{range.time}</TableCell>
            <TableCell>{range.descr}</TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

export function FirewallSchedule() {
  const t = useTranslations();
  const [schedules, setSchedules] = useState<ScheduleRow[]>();
  const [deleting, setDeleting] = useState<number>();
  const [savemsg, setSavemsg] = useState<string>();
  const [failure, setFailure] = useState<string>();

  const load = useCallback(() => {
    call<{ schedules: ScheduleRow[] }>("GET", LIST).then(
      (found) => setSchedules(found.schedules),
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);
  useEffect(load, [load]);

  const remove = async (id: number) => {
    setDeleting(undefined);
    try {
      const answer = await call<Answer & { savemsg?: string | null }>(
        "POST",
        LIST,
        { act: "del", id: String(id) },
      );
      setSavemsg(answer.savemsg ?? undefined);
      load();
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };

  const edit = (schedule: ScheduleRow) =>
    navigate(`${EDIT_PAGE}?id=${String(schedule.id)}`);
  const add = (
    <PageLink
      href={EDIT_PAGE}
      label={t("Add")}
      icon={<AddIcon fontSize="small" />}
    />
  );
  const columns: ListColumn<ScheduleRow>[] = [
    {
      id: "name",
      header: t("Name"),
      cell: (schedule) => (
        <>
          {schedule.name}{" "}
          {schedule.active && (
            <AccessTimeIcon
              fontSize="small"
              titleAccess={t("Schedule is currently active")}
              aria-label={t("Schedule is currently active")}
            />
          )}
        </>
      ),
    },
    {
      id: "ranges",
      header: t("Time Range(s)"),
      cell: (schedule) => <Ranges ranges={schedule.ranges} />,
    },
    {
      id: "descr",
      header: t("Description"),
      cell: (schedule) => schedule.descr,
    },
    {
      id: "commands",
      header: add,
      headerProps: { sx: { whiteSpace: "nowrap" } },
      cellProps: { sx: { whiteSpace: "nowrap" } },
      card: "hide",
      cell: (schedule) => (
        <>
          <PageLink
            href={`${EDIT_PAGE}?id=${String(schedule.id)}`}
            label={t("Edit")}
            icon={<EditIcon fontSize="small" />}
          />
          <IconButton
            size="small"
            aria-label={t("Delete")}
            title={t("Delete")}
            onClick={() => setDeleting(schedule.id)}
          >
            <DeleteIcon fontSize="small" />
          </IconButton>
          <PageLink
            href={`${EDIT_PAGE}?dup=${String(schedule.id)}`}
            label={t("Clone")}
            icon={<ContentCopyIcon fontSize="small" />}
          />
        </>
      ),
    },
  ];

  if (!schedules)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  return (
    <Stack spacing={2}>
      {savemsg && <Alert severity="info">{savemsg}</Alert>}
      {failure && <Alert severity="error">{failure}</Alert>}
      <Paper variant="outlined">
        <ListTable
          size="small"
          rows={schedules}
          rowKey={(schedule) => String(schedule.id)}
          rowProps={(schedule) => ({
            onDoubleClick: () => edit(schedule),
          })}
          open={edit}
          columns={columns}
          commands={(schedule) => [
            {
              command: "edit",
              label: t("Edit"),
              run: () => edit(schedule),
            },
            {
              command: "delete",
              label: t("Delete"),
              run: () => setDeleting(schedule.id),
            },
            {
              command: "copy",
              label: t("Clone"),
              run: () => navigate(`${EDIT_PAGE}?dup=${String(schedule.id)}`),
            },
          ]}
          // The stock header's Add link has no column on a phone's cards.
          phoneHead={add}
        />
      </Paper>
      {deleting !== undefined && (
        <Confirm
          title={t("Rules")}
          question={t("Do you really want to delete this schedule?")}
          onNo={() => setDeleting(undefined)}
          onYes={() => void remove(deleting)}
        />
      )}
    </Stack>
  );
}

interface Cell {
  id: string;
  day: number;
  toggle: string;
}

interface Month {
  value: string;
  label: string;
  title: string;
  weeks: (Cell | null)[][];
}

interface EditData {
  id: number | null;
  in_use: boolean;
  pconfig: { name: string | null; descr: string | null };
  ranges: Omit<Range, "counter">[];
  months: Month[];
  current_month: string;
}

/** `$monthArray` and `$dayArray`, as the script has them. */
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
/** The calendar's weekday headers. */
const HEADERS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

const SHADES: Record<string, string> = {
  red: "red",
  lightcoral: "lightcoral",
};

/** A small native select named for screen readers only, as the page's unlabelled ones. */
function Plain({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: string;
  options: [string, string][];
  onChange: (value: string) => void;
}) {
  return (
    <NativeSelect
      value={value}
      onChange={(event) => onChange(event.target.value)}
      inputProps={{ "aria-label": label }}
      size="small"
    >
      {options.map(([option, caption]) => (
        <option key={option} value={option}>
          {caption}
        </option>
      ))}
    </NativeSelect>
  );
}

const HOURS: [string, string][] = Array.from({ length: 24 }, (_, hour) => [
  String(hour),
  String(hour),
]);
const MINUTES: [string, string][] = ["00", "15", "30", "45", "59"].map(
  (minute) => [minute, minute],
);

export function FirewallScheduleEdit() {
  const t = useTranslations();
  const [data, setData] = useState<EditData>();
  const [name, setName] = useState("");
  const [descr, setDescr] = useState("");
  const [rows, setRows] = useState<Range[]>([]);
  const [calendar, setCalendar] = useState<Calendar>(emptyCalendar([]));
  const [month, setMonth] = useState("");
  const [rangeDescr, setRangeDescr] = useState("");
  const [alert, setAlert] = useState<string>();
  const [removing, setRemoving] = useState<number>();
  const [errors, setErrors] = useState<string[]>();
  const [failure, setFailure] = useState<string>();

  useEffect(() => {
    call<EditData>("GET", `${EDIT}${window.location.search}`).then(
      (found) => {
        setData(found);
        setName(found.pconfig.name ?? "");
        setDescr(found.pconfig.descr ?? "");
        setRows(found.ranges.map((range, counter) => ({ ...range, counter })));
        const ids = found.months.flatMap((shown) =>
          shown.weeks.flat().flatMap((cell) => (cell ? [cell.id] : [])),
        );
        setCalendar(emptyCalendar(ids));
        setMonth(found.months[0]?.value ?? "");
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);

  if (!data)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );

  const time = calendar.time;
  const setTime = (key: keyof typeof time, value: string) =>
    setCalendar((current) => ({
      ...current,
      time: { ...current.time, [key]: value },
    }));
  const toggle = (id: string) =>
    setCalendar((current) => dayToggle(current, id));
  const clear = () => {
    setCalendar((current) => ({
      ...emptyCalendar(current.cells.keys()),
      time: { ...CLEARED_TIME },
    }));
    setMonth(data.months[0]?.value ?? "");
    setRangeDescr("");
  };
  // `processEntries()`, then `addTimeRange()`.
  const add = () => {
    setAlert(undefined);
    const [startHour, startMin, stopHour, stopMin] = [
      time.startHour,
      time.startMin,
      time.stopHour,
      time.stopMin,
    ].map((part) => parseInt(part, 10));
    if ((startHour ?? 0) > (stopHour ?? 0)) {
      setAlert("Error: Start Hour cannot be greater than Stop Hour.");
      return;
    }
    if (startHour === stopHour && (startMin ?? 0) > (stopMin ?? 0)) {
      setAlert("Error: Start Minute cannot be greater than Stop Minute.");
      return;
    }
    if (calendar.selected === "") {
      setAlert("You must select at least 1 day before adding time");
      return;
    }
    const counter = firstFreeCounter(rows.map((row) => row.counter));
    const added = addTimeRange(
      calendar,
      {
        start: `${time.startHour}:${time.startMin}`,
        stop: `${time.stopHour}:${time.stopMin}`,
        descr: rangeDescr,
      },
      counter,
      MONTHS.map((month) => t(month)),
      DAYS.map((day) => t(day)),
    );
    setRows((current) => [...current, ...added.rows]);
    setCalendar(added.state);
    setMonth(data.months[0]?.value ?? "");
    setRangeDescr("");
  };
  // `editRow()`: refused while days are chosen and not added.
  const edit = (row: Range) => {
    if (calendar.selected !== "") {
      setAlert(
        "You have not saved the specified time range. Please click 'Add Time' button to save the time range.",
      );
      return;
    }
    const edited = editRange(calendar, row);
    setCalendar(edited);
    if (edited.month) setMonth(edited.month);
    setRangeDescr(row.descr);
    setRows((current) => current.filter((other) => other !== row));
  };
  const save = async () => {
    if (calendar.selected !== "") {
      setAlert(
        "You have not saved the specified time range. Please click 'Add Time' button to save the time range.",
      );
      return;
    }
    const body: Record<string, string> = {
      name,
      descr,
      monthsel: month,
      starttimehour: time.startHour,
      starttimemin: time.startMin,
      stoptimehour: time.stopHour,
      stoptimemin: time.stopMin,
      timerangedescr: rangeDescr,
    };
    for (const row of rows) {
      const n = String(row.counter);
      body[`starttime${n}`] = row.start;
      body[`stoptime${n}`] = row.stop;
      body[`timedescr${n}`] = row.descr;
      body[`schedule${n}`] = row.days;
    }
    body.submit = "Save";
    if (data.id !== null) body.id = String(data.id);
    try {
      const answer = await call<Answer>("POST", EDIT, body);
      if (answer.result === "failed") {
        setErrors(answer.input_errors ?? []);
        window.scrollTo(0, 0);
      } else navigate(answer.location ?? LIST_PAGE);
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };

  const shown = data.months.find((option) => option.value === month);
  return (
    <Stack spacing={2}>
      {errors && <InputErrors errors={errors} />}
      {failure && <Alert severity="error">{failure}</Alert>}
      {alert && (
        <Alert severity="warning" onClose={() => setAlert(undefined)}>
          {alert}
        </Alert>
      )}
      <Paper variant="outlined">
        <Table sx={STACKED_TABLE} size="small">
          <TableBody sx={STACKED_BODY}>
            <TableRow sx={STACKED_ROW}>
              <TableCell sx={STACKED_CELL} colSpan={2}>
                <strong>{t("Schedule information")}</strong>
              </TableCell>
            </TableRow>
            <Row title={t("Name")}>
              {data.in_use && data.id !== null ? (
                <>
                  {name}
                  <p>
                    {t(
                      "This schedule is in use so the name may not be modified!",
                    )}
                  </p>
                </>
              ) : (
                <TextField
                  size="small"
                  label={t("Name")}
                  value={name}
                  onChange={(event) => setName(event.target.value)}
                />
              )}
            </Row>
            <Row title={t("Description")}>
              <TextField
                size="small"
                label={t("Description")}
                value={descr}
                onChange={(event) => setDescr(event.target.value)}
              />
            </Row>
            <Row title={t("Month")}>
              <Plain
                label={t("Month")}
                value={month}
                options={data.months.map((option) => [
                  option.value,
                  option.label,
                ])}
                onChange={setMonth}
              />
              {shown && (
                <Box sx={{ overflowX: "auto", maxWidth: "100%" }}>
                  <Table size="small" sx={{ width: "auto", mt: 2 }}>
                    <TableHead>
                      <TableRow>
                        <TableCell colSpan={7} align="center">
                          {shown.title}
                        </TableCell>
                      </TableRow>
                      <TableRow>
                        {HEADERS.map((header, at) => (
                          <TableCell key={header} align="center">
                            <ButtonBase
                              onClick={() => toggle(`w1p${String(at + 1)}`)}
                            >
                              <u>{t(header)}</u>
                            </ButtonBase>
                          </TableCell>
                        ))}
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {shown.weeks.map((week, row) => (
                        <TableRow key={`${shown.value}:${String(row)}`}>
                          {week.map((cell, at) =>
                            cell ? (
                              <TableCell
                                key={cell.id}
                                align="center"
                                sx={{
                                  backgroundColor:
                                    SHADES[calendar.cells.get(cell.id) ?? ""],
                                }}
                              >
                                <ButtonBase onClick={() => toggle(cell.toggle)}>
                                  {cell.day}
                                </ButtonBase>
                              </TableCell>
                            ) : (
                              <TableCell key={`blank${String(at)}`} />
                            ),
                          )}
                        </TableRow>
                      ))}
                    </TableBody>
                  </Table>
                </Box>
              )}
            </Row>
            <Row title={t("Time")}>
              <Box sx={{ overflowX: "auto", maxWidth: "100%" }}>
                <Table size="small" sx={{ width: "auto" }}>
                  <TableBody>
                    <TableRow>
                      <TableCell>{t("Start Time")}</TableCell>
                      <TableCell>{t("Stop Time")}</TableCell>
                    </TableRow>
                    <TableRow>
                      <TableCell>
                        <Plain
                          label={t("Start Time")}
                          value={time.startHour}
                          options={HOURS}
                          onChange={(value) => setTime("startHour", value)}
                        />
                        <Plain
                          label={`${t("Start Time")} minutes`}
                          value={time.startMin}
                          options={MINUTES}
                          onChange={(value) => setTime("startMin", value)}
                        />
                      </TableCell>
                      <TableCell>
                        <Plain
                          label={t("Stop Time")}
                          value={time.stopHour}
                          options={HOURS}
                          onChange={(value) => setTime("stopHour", value)}
                        />
                        <Plain
                          label={`${t("Stop Time")} minutes`}
                          value={time.stopMin}
                          options={MINUTES}
                          onChange={(value) => setTime("stopMin", value)}
                        />
                      </TableCell>
                    </TableRow>
                  </TableBody>
                </Table>
              </Box>
            </Row>
            <Row title={t("Time Range Description")}>
              <TextField
                size="small"
                label={t("Time Range Description")}
                value={rangeDescr}
                onChange={(event) => setRangeDescr(event.target.value)}
              />
            </Row>
            <Row title="">
              <Box sx={{ display: "flex", gap: 1 }}>
                <Button variant="outlined" onClick={add}>
                  {t("Add Time")}
                </Button>
                <Button variant="outlined" onClick={clear}>
                  {t("Clear Selection")}
                </Button>
              </Box>
            </Row>
            <TableRow sx={STACKED_ROW}>
              <TableCell sx={STACKED_CELL} component="th" colSpan={2}>
                {t("Schedule repeat")}
              </TableCell>
            </TableRow>
            <Row title={t("Configured Ranges")}>
              <Box sx={{ overflowX: "auto", maxWidth: "100%" }}>
                <Table size="small">
                  <TableBody>
                    <TableRow>
                      <TableCell sx={{ width: "35%" }}>{t("Day(s)")}</TableCell>
                      <TableCell sx={{ width: "12%" }}>
                        {t("Start Time")}
                      </TableCell>
                      <TableCell sx={{ width: "11%" }}>
                        {t("Stop Time")}
                      </TableCell>
                      <TableCell sx={{ width: "42%" }}>
                        {t("Description")}
                      </TableCell>
                    </TableRow>
                    {rows.map((row) => (
                      <TableRow key={`${String(row.counter)}:${row.days}`}>
                        <TableCell>
                          <span>{row.label}</span>
                        </TableCell>
                        {[row.start, row.stop, row.descr].map((value, at) => (
                          <TableCell key={String(at)}>
                            <TextField
                              size="small"
                              variant="standard"
                              value={value}
                              slotProps={{ htmlInput: { readOnly: true } }}
                            />
                          </TableCell>
                        ))}
                        <TableCell>
                          <IconButton
                            size="small"
                            aria-label={t("Edit")}
                            onClick={() => edit(row)}
                          >
                            <EditIcon fontSize="small" />
                          </IconButton>
                        </TableCell>
                        <TableCell>
                          <IconButton
                            size="small"
                            aria-label={t("Delete")}
                            onClick={() => setRemoving(rows.indexOf(row))}
                          >
                            <DeleteIcon fontSize="small" />
                          </IconButton>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </Box>
            </Row>
            <Row title="">
              <Box sx={{ display: "flex", gap: 1 }}>
                <Button variant="contained" onClick={() => void save()}>
                  {t("Save")}
                </Button>
                <Button variant="outlined" onClick={() => navigate(LIST_PAGE)}>
                  {t("Cancel")}
                </Button>
              </Box>
            </Row>
          </TableBody>
        </Table>
      </Paper>
      {removing !== undefined && (
        <Confirm
          title={t("Schedules")}
          question="Do you really want to delete this time range?"
          onNo={() => setRemoving(undefined)}
          onYes={() => {
            const at = removing;
            setRemoving(undefined);
            setRows((current) => current.filter((_, index) => index !== at));
          }}
        />
      )}
    </Stack>
  );
}
