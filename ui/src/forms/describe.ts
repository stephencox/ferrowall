import { ApiError } from "../api";

/** A failed call, for the person reading the page. */
export function describe(error: unknown): string {
  return error instanceof ApiError
    ? `HTTP ${error.status}`
    : error instanceof Error
      ? error.message
      : String(error);
}
