// Compares one API answer from the stock GUI with ferrowall's, as a client of the API sees it:
// the same keys in the same order, the same values, lists as lists and objects as objects.

/**
 * Parses JSON keeping object key order exactly, which JSON.parse does not do for keys that
 * look like integers. Objects become { object: [[key, value], ...] }.
 */
export function parseOrdered(text) {
  let at = 0;
  const fail = (what) => {
    throw new SyntaxError(`${what} at offset ${at}`);
  };
  const space = () => {
    while (/\s/.test(text[at] ?? "")) at += 1;
  };
  const literal = () => {
    const match = /^(?:true|false|null|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)/.exec(
      text.slice(at),
    );
    if (!match) fail("unexpected character");
    at += match[0].length;
    return JSON.parse(match[0]);
  };
  const string = () => {
    const match = /^"(?:[^"\\]|\\.)*"/.exec(text.slice(at));
    if (!match) fail("unterminated string");
    at += match[0].length;
    return JSON.parse(match[0]);
  };
  const value = () => {
    space();
    const c = text[at];
    if (c === "{") {
      at += 1;
      const entries = [];
      space();
      if (text[at] === "}") {
        at += 1;
        return { object: entries };
      }
      for (;;) {
        space();
        const key = string();
        space();
        if (text[at] !== ":") fail("expected ':'");
        at += 1;
        entries.push([key, value()]);
        space();
        if (text[at] === ",") at += 1;
        else if (text[at] === "}") {
          at += 1;
          return { object: entries };
        } else fail("expected ',' or '}'");
      }
    }
    if (c === "[") {
      at += 1;
      const items = [];
      space();
      if (text[at] === "]") {
        at += 1;
        return items;
      }
      for (;;) {
        items.push(value());
        space();
        if (text[at] === ",") at += 1;
        else if (text[at] === "]") {
          at += 1;
          return items;
        } else fail("expected ',' or ']'");
      }
    }
    return c === '"' ? string() : literal();
  };
  const result = value();
  space();
  if (at !== text.length) fail("trailing text");
  return result;
}

const isObject = (v) =>
  v !== null && typeof v === "object" && !Array.isArray(v);
const kind = (v) =>
  isObject(v)
    ? "object"
    : Array.isArray(v)
      ? "list"
      : v === null
        ? "null"
        : typeof v === "boolean"
          ? "boolean"
          : "scalar";
const show = (v) =>
  JSON.stringify(isObject(v) ? Object.fromEntries(v.object) : v)?.slice(0, 90);

const MAX_DIFFERENCES = 7;

function walk(php, rust, path, mask, out) {
  if (out.length >= MAX_DIFFERENCES || mask.values.includes(path)) return;
  if (kind(php) !== kind(rust)) {
    out.push(`${path || "."}: PHP ${show(php)} ferrowall ${show(rust)}`);
    return;
  }
  if (isObject(php)) {
    // A map keyed by live data (Unbound's top domains): its keys move between two reads, so
    // only its values are held to the stock values' shape, as a live list's entries are.
    const mapKey = path.slice(path.lastIndexOf(".") + 1);
    if (mask.maps.includes(mapKey)) {
      walk(
        php.object.map(([, value]) => value),
        rust.object.map(([, value]) => value),
        path,
        { ...mask, shape: true },
        out,
      );
      return;
    }
    const phpKeys = php.object.map(([key]) => key);
    const rustKeys = rust.object.map(([key]) => key);
    const phpOnly = phpKeys.filter((key) => !rustKeys.includes(key));
    const rustOnly = rustKeys.filter((key) => !phpKeys.includes(key));
    if (phpOnly.length || rustOnly.length) {
      out.push(
        `${path || "."}: keys only in PHP ${JSON.stringify(phpOnly.slice(0, 6))}, only in ferrowall ${JSON.stringify(rustOnly.slice(0, 6))}`,
      );
    } else if (phpKeys.join("\u0000") !== rustKeys.join("\u0000")) {
      out.push(
        `${path || "."}: key order PHP ${JSON.stringify(phpKeys.slice(0, 8))} ferrowall ${JSON.stringify(rustKeys.slice(0, 8))}`,
      );
    }
    const rustByKey = new Map(rust.object);
    for (const [key, value] of php.object) {
      if (rustByKey.has(key))
        walk(value, rustByKey.get(key), `${path}.${key}`, mask, out);
    }
    return;
  }
  if (Array.isArray(php)) {
    // A live list named by the `lists` mask (a queue's flows) is held to its entries' shape
    // only, as a whole answer is with `shape`.
    const listKey = path.slice(path.lastIndexOf(".") + 1);
    if (!mask.shape && mask.lists.includes(listKey)) {
      rust.forEach((item, index) => {
        likeAnEntry(
          php,
          item,
          `${path}[${index}]`,
          { ...mask, shape: true, entry: true },
          out,
        );
      });
      return;
    }
    if (mask.shape) {
      // A live list (processes, states, counters) changes length between two reads; every
      // entry must still look like the stock one. Only a list at the same place in both
      // answers must be empty in both or full in both: an entry is held against the stock
      // list's first entry, whose own lists may be full where this entry's are empty.
      if (!mask.entry && (php.length === 0) !== (rust.length === 0)) {
        out.push(
          `${path}: list empty in ${php.length ? "ferrowall" : "PHP"} only`,
        );
      }
      rust.forEach((item, index) => {
        likeAnEntry(
          php,
          item,
          `${path}[${index}]`,
          { ...mask, entry: true },
          out,
        );
      });
      return;
    }
    if (php.length !== rust.length)
      out.push(
        `${path}: list length PHP ${php.length} ferrowall ${rust.length}`,
      );
    php.slice(0, rust.length).forEach((item, index) => {
      walk(item, rust[index], `${path}[${index}]`, mask, out);
    });
    return;
  }
  // A live field (a table's counters) may differ wherever it is, but must be there.
  if (mask.keys.includes(path.slice(path.lastIndexOf(".") + 1))) return;
  // PHP's API answers mix numbers and numeric strings for the same field; a client reads both.
  if (!mask.shape && php !== rust && String(php) !== String(rust)) {
    out.push(`${path}: PHP ${show(php)} ferrowall ${show(rust)}`);
  }
}

/**
 * A live list's entry against the stock list's entries. With a `kind` mask (the firewall
 * log's `protoname`: a TCP entry has fields a UDP one lacks) it must look like one of the
 * stock entries of its own kind, or like any of them when stock listed none of that kind
 * this time; without one, like the first stock entry.
 */
function likeAnEntry(php, item, path, mask, out) {
  if (php.length === 0) return;
  const kindOf = (entry) =>
    isObject(entry)
      ? entry.object.find(([key]) => key === mask.kind)?.[1]
      : undefined;
  if (mask.kind) {
    const own = php.filter((entry) => kindOf(entry) === kindOf(item));
    const candidates = own.length ? own : php;
    for (const entry of candidates) {
      const found = [];
      walk(entry, item, path, mask, found);
      if (found.length === 0) return;
    }
    walk(candidates[0], item, path, mask, out);
    return;
  }
  walk(php[0], item, path, mask, out);
}

/**
 * @param {string} phpText the stock GUI's answer
 * @param {string} rustText ferrowall's answer
 * @param {{ values?: string[], keys?: string[], lists?: string[], maps?: string[], shape?: boolean, kind?: string }} mask
 *   paths whose values may differ, field names whose values may differ wherever they are,
 *   names of live lists compared by their entries' shape, names of maps keyed by live data
 *   compared by their values' shape, `shape` for answers that are
 *   live (counters, process lists) and differ on every read, and `kind`, the field a live
 *   list's entries are matched by
 * @returns {string[]} the differences; empty when the answers are the same
 */
export function apiCompare(phpText, rustText, mask = {}) {
  // Both GUIs escape HTML in JSON for session clients only; API key clients get it raw. Each
  // side is unescaped, so an answer compares the same whichever way it came.
  const unescapeHtml = (text) =>
    text.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&");
  const unescaped = unescapeHtml(phpText);
  const parse = (text) => {
    try {
      return { json: true, value: parseOrdered(text) };
    } catch {
      return { json: false, text: text.slice(0, 200) };
    }
  };
  const php = parse(unescaped);
  const rust = parse(unescapeHtml(rustText));
  if (!php.json || !rust.json) {
    const same = !php.json && !rust.json && php.text === rust.text;
    return same
      ? []
      : [
          `not JSON: PHP ${JSON.stringify(php.text ?? "(JSON)")} ferrowall ${JSON.stringify(rust.text ?? "(JSON)")}`,
        ];
  }
  const out = [];
  walk(
    php.value,
    rust.value,
    "",
    {
      values: mask.values ?? [],
      keys: mask.keys ?? [],
      lists: mask.lists ?? [],
      maps: mask.maps ?? [],
      shape: mask.shape ?? false,
      kind: mask.kind,
    },
    out,
  );
  return out;
}

/**
 * Compares two answers as `{ status, text }`: the HTTP status first, then the body.
 * @returns {string[]} the differences; empty when the answers are the same
 */
export function compareAnswers(php, rust, mask = {}) {
  const status =
    php.status === rust.status
      ? []
      : [`HTTP status PHP ${php.status} ferrowall ${rust.status}`];
  return [...status, ...apiCompare(php.text, rust.text, mask)];
}
