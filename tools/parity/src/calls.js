// Groups the timed server calls of a run by endpoint, so the slow ones stand out.

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** `path` without its query, a UUID or a run of digits after the last `/` made `*`. */
export function groupPath(path) {
  const bare = path.split("?")[0] ?? "";
  const cut = bare.lastIndexOf("/");
  const last = bare.slice(cut + 1);
  return UUID.test(last) || /^\d+$/.test(last)
    ? `${bare.slice(0, cut + 1)}*`
    : bare;
}

function median(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const mid = sorted.length >> 1;
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
}

/**
 * One entry per method and grouped path, with the count, median and max of `ms` and the
 * pages that made the call (unique, first seen first); slowest median first.
 */
export function summarizeCalls(records) {
  const groups = new Map();
  for (const { page, method, path, ms } of records) {
    const grouped = groupPath(path);
    const key = `${method} ${grouped}`;
    const group = groups.get(key) ?? {
      path: grouped,
      method,
      times: [],
      pages: [],
    };
    group.times.push(ms);
    if (!group.pages.includes(page)) group.pages.push(page);
    groups.set(key, group);
  }
  return [...groups.values()]
    .map(({ path, method, times, pages }) => ({
      path,
      method,
      count: times.length,
      median: median(times),
      max: Math.max(...times),
      pages,
    }))
    .sort((a, b) => b.median - a.median);
}
