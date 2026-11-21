import { expect, test } from "vitest";
import { ApiError } from "../api";
import { describe } from "./describe";

test("a refusal reads as the stock dialog shows it", () => {
  // api.php's error_output(): the stock layout's dialog shows errorTitle over errorMessage,
  // the message as HTML (so its htmlspecialchars() entities read as the characters).
  const refused = new ApiError(500, {
    errorTitle: "Alias in use",
    errorMessage: "\n[filter.rule.0/source.address] Lab &lt;rule&gt;",
  });
  expect(describe(refused)).toBe(
    "Alias in use: [filter.rule.0/source.address] Lab <rule>",
  );
  expect(
    describe(new ApiError(500, { errorMessage: "Unexpected error" })),
  ).toBe("Unexpected error");
  // Nothing PHP said: the status.
  expect(describe(new ApiError(502, "Bad gateway"))).toBe("HTTP 502");
});
