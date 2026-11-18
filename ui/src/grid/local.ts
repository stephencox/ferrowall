// What a grid with `ajax: false` does with the rows it holds (opnsense_bootgrid.js over
// Tabulator): search them for the phrase, sort them by a column with that column's sorter,
// and cut out the page.
import {
  shownValue,
  type Row,
  type SearchRequest,
  type SearchResult,
} from "./search";

export type Sorter = (a: string, b: string) => number;

const UNITS: Record<string, number> = { B: 0, K: 1, M: 2, G: 3, T: 4 };

/** The `memsize` sorter: "32K", "4096M", "1G" as bytes. */
export const memsize: Sorter = (a, b) => bytes(a) - bytes(b);

function bytes(size: string): number {
  const match = /^([\d.]+)\s*([BKMGT])?/i.exec(size.trim());
  if (!match) return 0;
  const unit = UNITS[(match[2] ?? "B").toUpperCase()] ?? 0;
  return Number(match[1]) * 1024 ** unit;
}

const text: Sorter = (a, b) => a.localeCompare(b, undefined, { numeric: true });

export function localSearch(
  rows: Row[],
  request: SearchRequest,
  sorters: Record<string, Sorter> = {},
): SearchResult {
  const phrase = (request.searchPhrase ?? "").toLowerCase();
  let found = phrase
    ? rows.filter((row) =>
        Object.keys(row).some((key) =>
          shownValue(row, key).toLowerCase().includes(phrase),
        ),
      )
    : [...rows];
  const [column, dir] = Object.entries(request.sort)[0] ?? [];
  if (column) {
    const sorter = sorters[column] ?? text;
    found = found.sort(
      (a, b) =>
        sorter(shownValue(a, column), shownValue(b, column)) *
        (dir === "desc" ? -1 : 1),
    );
  }
  const total = found.length;
  const page =
    request.rowCount === -1
      ? found
      : found.slice(
          (request.current - 1) * request.rowCount,
          request.current * request.rowCount,
        );
  return { rows: page, rowCount: page.length, total, current: request.current };
}
