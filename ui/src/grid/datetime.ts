// The stock grid's `isodatetime` and `datetime` formatters (opnsense_bootgrid.js): a date
// as `moment(new Date(value).getTime()).format("lll")`, or from seconds since the epoch as
// `moment(parseInt(value) * 1000).format("lll")`: moment's English `MMM D, YYYY h:mm A` in
// the browser's own time zone; nothing for no value.
const MONTHS = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
];

/** moment's `lll` of `date`, or "Invalid date". */
function lll(date: Date): string {
  if (Number.isNaN(date.getTime())) return "Invalid date";
  const hours = date.getHours();
  const minutes = String(date.getMinutes()).padStart(2, "0");
  const hour = hours % 12 === 0 ? 12 : hours % 12;
  return `${MONTHS[date.getMonth()] ?? ""} ${date.getDate()}, ${date.getFullYear()} ${hour}:${minutes} ${hours < 12 ? "AM" : "PM"}`;
}

export function isoDateTime(value: string): string {
  return value ? lll(new Date(value)) : "";
}

export function dateTime(value: string): string {
  return value ? lll(new Date(Number.parseInt(value, 10) * 1000)) : "";
}
