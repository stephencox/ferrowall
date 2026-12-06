// BaseWidget.js's `_formatField()`: a size in powers of 1000 with its unit (`B` or `b`),
// nothing for a value that isn't above zero.
const PREFIXES = ["", "K", "M", "G", "T", "P", "E", "Z", "Y"];

export function formatField(
  value: unknown,
  decimals = 2,
  bits = false,
): string {
  const number = Number(value);
  if (Number.isNaN(number) || number <= 0) return "";
  const index = Math.floor(Math.log(number) / Math.log(1000));
  const suffix = bits ? "b" : "B";
  if (index > 0)
    return `${(number / Math.pow(1000, index)).toFixed(decimals)} ${PREFIXES[index] ?? ""}${suffix}`;
  return `${number.toFixed(decimals)} ${suffix}`;
}

/** `_formatBytes()`. */
export function formatBytes(value: unknown, decimals = 2): string {
  return formatField(value, decimals);
}

/** `parseInt()` of a value as JavaScript reads it: its leading integer, else NaN. */
export function parseInteger(value: unknown): number {
  return Number.parseInt(String(value), 10);
}
