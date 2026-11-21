import { ApiError } from "../api";
import { decodeEntities } from "../html";

/** What PHP said of a failed call (api.php's error_output(): errorTitle, errorMessage), as
 * the stock layout's dialog shows it: the title, then the message read as HTML. */
function said(body: unknown): string | undefined {
  if (typeof body !== "object" || body === null) return undefined;
  const { errorTitle, errorMessage } = body as Record<string, unknown>;
  if (typeof errorMessage !== "string") return undefined;
  const message = decodeEntities(errorMessage).trim();
  return typeof errorTitle === "string" && errorTitle !== ""
    ? `${errorTitle}: ${message}`
    : message;
}

/** A failed call, for the person reading the page. */
export function describe(error: unknown): string {
  if (error instanceof ApiError)
    return said(error.body) ?? `HTTP ${error.status}`;
  return error instanceof Error ? error.message : String(error);
}
