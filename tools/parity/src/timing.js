// The arithmetic of the timing script: medians, nearest-rank 95th percentiles and the samples
// past the spec's targets. The browser side is bin/timing.mjs.

/** The spec's targets, in milliseconds. */
export const LAYOUT_TARGET = 200;
export const REVISIT_TARGET = 100;

/** @param {number[]} sorted ascending */
function median(sorted) {
  const mid = sorted.length >> 1;
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

/** Nearest rank: the value at position ceil(0.95 n) of the ascending values. */
function p95(sorted) {
  return sorted[Math.ceil(0.95 * sorted.length) - 1];
}

/** @param {(number | null)[]} values */
function stats(values) {
  const sorted = values.filter((value) => value !== null).sort((a, b) => a - b);
  if (sorted.length === 0) return { median: null, p95: null, count: 0 };
  return { median: median(sorted), p95: p95(sorted), count: sorted.length };
}

/**
 * @param {{url: string, layout: number | null, data: number | null,
 *   revisit: number | null}[]} samples milliseconds; null is not measured
 */
export function summarize(samples) {
  const column = (key) => {
    const { median, p95 } = stats(samples.map((sample) => sample[key]));
    return { median, p95 };
  };
  const over = [];
  for (const { url, layout, revisit } of samples) {
    if (layout !== null && layout > LAYOUT_TARGET)
      over.push({ url, what: "layout", ms: layout });
    if (revisit !== null && revisit > REVISIT_TARGET)
      over.push({ url, what: "revisit", ms: revisit });
  }
  return {
    pages: samples.length,
    layout: column("layout"),
    data: column("data"),
    revisit: {
      ...column("revisit"),
      count: stats(samples.map((sample) => sample.revisit)).count,
    },
    over,
  };
}

/**
 * The value of `main[data-path]` for a page's URL: the Shell sets it to the pathname and the
 * search, without the hash.
 * @param {string} url
 */
export function markerPath(url) {
  const { pathname, search } = new URL(url, "http://host");
  return pathname + search;
}

/** The selector for the `main` showing `path`; the value is a quoted, escaped string. */
export function markerSelector(path) {
  return `main[data-path=${JSON.stringify(path)}]`;
}

/**
 * The requests in flight. A request is tracked by the object itself, so one that began before
 * tracking did (its end is then unmatched) can't push the count below what is really pending.
 * @param {() => number} [now]
 */
export function flightTracker(now = () => performance.now()) {
  const pending = new Set();
  return {
    lastDone: 0,
    start(request) {
      pending.add(request);
    },
    end(request) {
      pending.delete(request);
      this.lastDone = now();
    },
    get busy() {
      return pending.size > 0;
    },
  };
}
