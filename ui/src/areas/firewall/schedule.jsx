// Firewall: Settings: Schedules (firewall_schedule.php + firewall_schedule_edit.php).
import { Fragment, useEffect, useMemo, useState, useTransition } from "react";
import { Clock, CopyPlus, LoaderCircle, Pencil, Plus, Trash2 } from "lucide-react";
import { Modal, useToast } from "../../components/ui.jsx";
import { failure, getJson, postJson } from "../../lib/api.js";
import { useApi } from "./kit.jsx";
import { leaveLegacy, useRouteParts } from "../../lib/router.js";
import "./schedule/schedule.css";

const api = "/api/firewall/schedule";
const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS = ["Mon", "Tues", "Wed", "Thur", "Fri", "Sat", "Sun"];
const HEAD = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

function ScheduleList({ onEdit }) {
  const toast = useToast();
  const { data, loading, reload } = useApi(`${api}/search_schedule`, { method: "POST" });
  const [message, setMessage] = useState("");
  const [confirm, setConfirm] = useState(null);
  const [, start] = useTransition();
  const rows = data?.rows ?? [];
  function remove(id) {
    start(async () => {
      const result = await postJson(`${api}/del_schedule/${id}`, {});
      if (result?.result === "deleted") {
        setMessage("");
        reload();
      } else if (result?.message) setMessage(result.message);
      else toast(failure(result, "The schedule was not deleted."), "bad");
    });
  }
  return (
    <section className="panel grid">
      {message ? <div className="notice"><p>{message}</p></div> : null}
      <div className={loading ? "table-wrap stale" : "table-wrap"}>
        <table>
          <thead>
            <tr>
              <th>Name</th>
              <th>Time Range(s)</th>
              <th>Description</th>
              <th className="actions">
                <button type="button" className="btn primary" title="Add" onClick={() => onEdit({})}>
                  <Plus size={15} />
                </button>
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.id} onDoubleClick={() => onEdit({ id: row.id })}>
                <td>
                  {row.name} {row.active ? <Clock size={14} aria-label="Schedule is currently active" title="Schedule is currently active" /> : null}
                </td>
                <td>
                  <table className="fw-subtable">
                    <tbody>
                      {row.timerange.map((range, index) => (
                        <tr key={index}>
                          <td>{range.days.map((line, i) => <Fragment key={i}>{i ? <br /> : null}{line}</Fragment>)}</td>
                          <td className="fw-mono">{`${range.starttime}-${range.stoptime}`}</td>
                          <td>{range.rangedescr}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </td>
                <td>{row.descr}</td>
                <td className="actions">
                  <button type="button" className="icon" title="Edit" aria-label="Edit" onClick={() => onEdit({ id: row.id })}><Pencil size={15} /></button>
                  <button type="button" className="icon danger" title="Delete" aria-label="Delete" onClick={() => setConfirm(row.id)}><Trash2 size={15} /></button>
                  <button type="button" className="icon" title="Clone" aria-label="Clone" onClick={() => onEdit({ dup: row.id })}><CopyPlus size={15} /></button>
                </td>
              </tr>
            ))}
            {/* firewall_schedule.php renders no row for an empty list. */}
          </tbody>
        </table>
      </div>
      {confirm !== null ? (
        <Modal
          title="Rules"
          onClose={() => setConfirm(null)}
          footer={
            <>
              <div className="grow" />
              <button type="button" className="btn" onClick={() => setConfirm(null)}>No</button>
              <button type="button" className="btn danger" onClick={() => { remove(confirm); setConfirm(null); }}>Yes</button>
            </>
          }
        >
          <p>Do you really want to delete this schedule?</p>
        </Modal>
      ) : null}
    </section>
  );
}

/** ISO week number and weekday (1 = Mon), as PHP's date("W") / date("w"). */
function isoWeek(date) {
  const d = new Date(Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()));
  const day = d.getUTCDay() || 7;
  d.setUTCDate(d.getUTCDate() + 4 - day);
  const yearStart = new Date(Date.UTC(d.getUTCFullYear(), 0, 1));
  return [Math.ceil(((d - yearStart) / 86400000 + 1) / 7), day];
}

/** The twelve months from the current one, as the edit page's month picker. */
function months() {
  const now = new Date();
  return Array.from({ length: 12 }, (_, offset) => {
    const first = new Date(now.getFullYear(), now.getMonth() + offset, 1);
    return { year: first.getFullYear(), month: first.getMonth() + 1 };
  });
}

/** Ranges text as addTimeRange() builds it ("Mon - Wed", "November 15-16"). */
function friendly(tokens) {
  const dated = tokens.filter((t) => t.includes("-")).map((t) => ({ m: Number(t.slice(t.indexOf("m") + 1, t.indexOf("d"))), d: Number(t.slice(t.indexOf("d") + 1)) }));
  const repeating = tokens.filter((t) => t && !t.includes("-")).map(Number).sort((a, b) => a - b);
  const out = [];
  let first = null;
  dated.forEach((item, index) => {
    first = first ?? item;
    const next = dated[index + 1];
    if (!next || next.d !== item.d + 1 || next.m !== item.m) {
      out.push(item.d !== first.d ? `${MONTHS[first.m - 1]} ${first.d}-${item.d}` : `${MONTHS[first.m - 1]} ${item.d}`);
      first = null;
    }
  });
  const nr = out.join(", ");
  const r = [];
  let firstDay = null;
  repeating.forEach((day, index) => {
    firstDay = firstDay ?? day;
    if (repeating[index + 1] !== day + 1) {
      r.push(day !== firstDay ? `${DAYS[firstDay - 1]} - ${DAYS[day - 1]}` : DAYS[firstDay - 1]);
      firstDay = null;
    }
  });
  return { nr, r: r.join(", "), dated, repeating };
}

function ScheduleEdit({ target, onDone }) {
  const toast = useToast();
  const [form, setForm] = useState(null);
  const [errors, setErrors] = useState([]);
  const [month, setMonth] = useState(0);
  const [selected, setSelected] = useState(() => new Set());
  const [weekdays, setWeekdays] = useState(() => new Set());
  // The stock selects start on their first option except stoptimemin's selected "59";
  // only clearTime() (Clear Selection) sets 23:59.
  const [time, setTime] = useState({ sh: "0", sm: "00", eh: "0", em: "59" });
  const [rangeDescr, setRangeDescr] = useState("");
  const [pending, start] = useTransition();
  const calendar = useMemo(months, []);

  useEffect(() => {
    const url = target.name !== undefined
      ? `${api}/get_schedule?name=${encodeURIComponent(target.name)}`
      : target.id !== undefined ? `${api}/get_schedule/${target.id}` : target.dup !== undefined ? `${api}/get_schedule?dup=${target.dup}` : `${api}/get_schedule`;
    getJson(url).then((data) => setForm({ id: data?.id ?? null, inUse: Boolean(data?.in_use), ...data?.schedule, timerange: data?.schedule?.timerange ?? [] }));
  }, [target]);

  if (!form) return <section className="panel"><div className="skeleton"><span /><span /></div></section>;

  const cell = (year, m, d) => {
    const [week, pos] = isoWeek(new Date(year, m - 1, d));
    return `w${week}p${pos}-m${m}d${d}`;
  };

  function addTime() {
    const start = Number(time.sh) * 60 + Number(time.sm);
    const stop = Number(time.eh) * 60 + Number(time.em);
    if (Number(time.sh) > Number(time.eh)) return toast("Error: Start Hour cannot be greater than Stop Hour.", "bad");
    if (time.sh === time.eh && start > stop) return toast("Error: Start Minute cannot be greater than Stop Minute.", "bad");
    const tokens = [...selected].sort();
    const days = [...weekdays].sort();
    const ranges = [];
    const make = (schedule, label) => ({ schedule, starttime: `${time.sh}:${time.sm}`, stoptime: `${time.eh}:${time.em}`, timedescr: rangeDescr, days: [label] });
    if (tokens.length) ranges.push(make(tokens.join(","), friendly(tokens).nr));
    if (days.length) ranges.push(make(days.join(","), friendly(days.map(String)).r));
    if (!ranges.length) return undefined;
    setForm((current) => ({ ...current, timerange: [...current.timerange, ...ranges] }));
    setSelected(new Set());
    setWeekdays(new Set());
    setRangeDescr("");
    return undefined;
  }

  function editRow(index) {
    const range = form.timerange[index];
    const tokens = range.schedule.split(",").filter(Boolean);
    if (tokens.some((t) => t.includes("-"))) setSelected(new Set(tokens));
    else setWeekdays(new Set(tokens.map(Number)));
    const [sh, sm] = range.starttime.split(":");
    const [eh, em] = range.stoptime.split(":");
    setTime({ sh, sm, eh, em });
    setRangeDescr(range.timedescr ?? "");
    setForm((current) => ({ ...current, timerange: current.timerange.filter((_, i) => i !== index) }));
  }

  function save(event) {
    event.preventDefault();
    if (selected.size || weekdays.size) {
      toast("You have not saved the specified time range. Please click 'Add Time' button to save the time range.", "bad");
      return;
    }
    start(async () => {
      const body = { schedule: { name: form.name, descr: form.descr, timerange: form.timerange.map(({ schedule, starttime, stoptime, timedescr }) => ({ schedule, starttime, stoptime, timedescr })) } };
      const result = await postJson(form.id !== null ? `${api}/set_schedule/${form.id}` : `${api}/add_schedule`, body);
      if (result?.result === "saved") onDone();
      else setErrors(result?.errors ?? [failure(result, "Save failed.")]);
    });
  }

  const { year, month: monthNr } = calendar[month];
  const firstWeekday = (new Date(year, monthNr - 1, 1).getDay() + 6) % 7;
  const length = new Date(year, monthNr, 0).getDate();
  const weeks = [];
  let week = Array(firstWeekday).fill(null);
  for (let d = 1; d <= length; d++) {
    week.push(d);
    if (week.length === 7) {
      weeks.push(week);
      week = [];
    }
  }
  if (week.length) weeks.push([...week, ...Array(7 - week.length).fill(null)]);

  return (
    <form className="panel fw-section" onSubmit={save}>
      {errors.length ? (
        <div className="notice bad"><ul>{errors.map((e) => <li key={e}>{e}</li>)}</ul></div>
      ) : null}
      <h2>Schedule information</h2>
      <div className="field">
        <div className="field-label"><label htmlFor="fw-sched-name">Name</label></div>
        <div className="field-control">
          <input id="fw-sched-name" value={form.name} readOnly={form.inUse} onChange={(e) => setForm({ ...form, name: e.target.value })} />
          {form.inUse ? <p className="field-help">This schedule is in use so the name may not be modified!</p> : null}
        </div>
      </div>
      <div className="field">
        <div className="field-label"><label htmlFor="fw-sched-descr">Description</label></div>
        <div className="field-control">
          <input id="fw-sched-descr" value={form.descr} onChange={(e) => setForm({ ...form, descr: e.target.value })} />
          <p className="field-help">You may enter a description here for your reference (not parsed).</p>
        </div>
      </div>
      <div className="field">
        <div className="field-label"><label htmlFor="fw-sched-month">Month</label></div>
        <div className="field-control">
          <select id="fw-sched-month" value={month} onChange={(e) => setMonth(Number(e.target.value))}>
            {calendar.map((item, index) => <option key={index} value={index}>{`${MONTHS[item.month - 1]}_${String(item.year).slice(-2)}`}</option>)}
          </select>
          <table className="fw-calendar">
            <thead>
              <tr><th colSpan={7}>{`${MONTHS[monthNr - 1]}_${year}`}</th></tr>
              <tr>
                {HEAD.map((label, index) => (
                  <th key={label}>
                    <button type="button" className={weekdays.has(index + 1) ? "fw-day on-repeat" : "fw-day"} onClick={() => setWeekdays((current) => {
                      const next = new Set(current);
                      next.has(index + 1) ? next.delete(index + 1) : next.add(index + 1);
                      return next;
                    })}>
                      <u>{label}</u>
                    </button>
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {weeks.map((days, row) => (
                <tr key={row}>
                  {days.map((day, column) => {
                    if (!day) return <td key={column} />;
                    const token = cell(year, monthNr, day);
                    const on = selected.has(token);
                    return (
                      <td key={column}>
                        <button
                          type="button"
                          className={weekdays.has(column + 1) ? "fw-day on-repeat" : on ? "fw-day on" : "fw-day"}
                          onClick={() => setSelected((current) => {
                            const next = new Set(current);
                            next.has(token) ? next.delete(token) : next.add(token);
                            return next;
                          })}
                        >
                          {day}
                        </button>
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
          <p className="field-help">Click individual date to select that date only. Click the appropriate weekday Header to select all occurrences of that weekday.</p>
        </div>
      </div>
      <div className="field">
        <div className="field-label"><label>Time</label></div>
        <div className="field-control fw-toolbar">
          <span>Start Time</span>
          <select aria-label="Start hour" value={time.sh} onChange={(e) => setTime({ ...time, sh: e.target.value })}>{Array.from({ length: 24 }, (_, i) => <option key={i} value={String(i)}>{i}</option>)}</select>
          <select aria-label="Start minute" value={time.sm} onChange={(e) => setTime({ ...time, sm: e.target.value })}>{["00", "15", "30", "45", "59"].map((m) => <option key={m}>{m}</option>)}</select>
          <span>Stop Time</span>
          <select aria-label="Stop hour" value={time.eh} onChange={(e) => setTime({ ...time, eh: e.target.value })}>{Array.from({ length: 24 }, (_, i) => <option key={i} value={String(i)}>{i}</option>)}</select>
          <select aria-label="Stop minute" value={time.em} onChange={(e) => setTime({ ...time, em: e.target.value })}>{["00", "15", "30", "45", "59"].map((m) => <option key={m}>{m}</option>)}</select>
          <p className="field-help">Select the time range for the day(s) selected on the Month(s) above. A full day is 0:00-23:59.</p>
        </div>
      </div>
      <div className="field">
        <div className="field-label"><label htmlFor="fw-sched-rdescr">Time Range Description</label></div>
        <div className="field-control">
          <input id="fw-sched-rdescr" value={rangeDescr} onChange={(e) => setRangeDescr(e.target.value)} />
          <div className="fw-toolbar" style={{ marginTop: 8 }}>
            <button type="button" className="btn" onClick={addTime}>Add Time</button>
            <button type="button" className="btn" onClick={() => { setSelected(new Set()); setWeekdays(new Set()); setTime({ sh: "0", sm: "00", eh: "23", em: "59" }); setRangeDescr(""); }}>Clear Selection</button>
          </div>
        </div>
      </div>
      <h3 className="dialog-header">Schedule repeat</h3>
      <div className="field">
        <div className="field-label"><label>Configured Ranges</label></div>
        <div className="field-control">
          <table className="fw-subtable">
            <thead><tr><th>Day(s)</th><th>Start Time</th><th>Stop Time</th><th>Description</th><th /></tr></thead>
            <tbody>
              {form.timerange.map((range, index) => (
                <tr key={index}>
                  <td>{(range.days ?? []).join(", ")}</td>
                  <td className="fw-mono">{range.starttime}</td>
                  <td className="fw-mono">{range.stoptime}</td>
                  <td>{range.timedescr}</td>
                  <td className="actions">
                    <button type="button" className="icon" aria-label="Edit" onClick={() => editRow(index)}><Pencil size={15} /></button>
                    <button type="button" className="icon danger" aria-label="Delete" onClick={() => window.confirm("Do you really want to delete this time range?") && setForm((c) => ({ ...c, timerange: c.timerange.filter((_, i) => i !== index) }))}><Trash2 size={15} /></button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
      <div className="fw-toolbar">
        <button type="submit" className="btn primary" disabled={pending}>{pending ? <LoaderCircle size={15} className="spin" /> : null} Save</button>
        <button type="button" className="btn" onClick={onDone}>Cancel</button>
      </div>
    </form>
  );
}

const EDIT_PATH = "/firewall_schedule_edit.php";

export function Schedules() {
  const [editing, setEditing] = useState(null);
  // firewall_schedule_edit.php[?name=|dup=|id=] (the filter rules' schedule links, bookmarks):
  // the edit page, as PHP checks name, then dup, then id.
  const linked = useRouteParts();
  useEffect(() => {
    if (linked.path !== EDIT_PATH) return;
    const { query } = linked;
    if (query.get("name")) setEditing({ name: query.get("name") });
    else if (query.get("dup") !== null) setEditing({ dup: query.get("dup") });
    else if (query.get("id") !== null) setEditing({ id: query.get("id") });
    else setEditing({});
  }, [linked]);
  const done = () => {
    setEditing(null);
    leaveLegacy(EDIT_PATH, "/firewall_schedule.php");
  };
  return editing ? <ScheduleEdit key={JSON.stringify(editing)} target={editing} onDone={done} /> : <ScheduleList onEdit={setEditing} />;
}

export const pages = {
  "/firewall_schedule.php": { feature: null, parts: [{ type: "fwSchedules" }] },
};

export const parts = {
  fwSchedules: Schedules,
};
