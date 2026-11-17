// What a grid asks its search endpoint and what it answers, as opnsense_bootgrid.js's
// ajaxRequestFunc() sends it ({"current":1,"rowCount":50,"sort":{}}, a searchPhrase only
// when there is one) and searchBase() answers it.

export type Row = Record<string, unknown>;

export interface SearchRequest {
  current: number;
  /** -1 for every row. */
  rowCount: number;
  sort: Record<string, "asc" | "desc">;
  searchPhrase?: string;
}

export interface SearchResult {
  rows: Row[];
  rowCount: number;
  total: number;
  current: number;
}

/** The request, its keys in the order the stock grid sends them. */
export function searchRequest(
  current: number,
  rowCount: number,
  sort: Record<string, "asc" | "desc">,
  searchPhrase: string,
): SearchRequest {
  const request: SearchRequest = { current, rowCount, sort };
  if (searchPhrase !== "") request.searchPhrase = searchPhrase;
  return request;
}

/** A row's value for a column: its `%column` description when it has one. */
export function shownValue(row: Row, column: string): string {
  const value = row[`%${column}`] ?? row[column];
  return typeof value === "string"
    ? value
    : typeof value === "number" || typeof value === "boolean"
      ? String(value)
      : "";
}
