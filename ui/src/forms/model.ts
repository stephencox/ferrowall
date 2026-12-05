// A model's data to the form's fields and back, as opnsense.js's setFormData() and
// getFormData() map the API's JSON to the inputs by their ids (`hasync.pfsyncpeerip`).
import { decodeEntities } from "../html";
import type {
  FieldDefinition,
  FieldValue,
  FormDefinition,
  Option,
} from "./types";

export interface ModelData {
  values: Record<string, FieldValue>;
  /** Each select's options, in the order the API gave them. */
  options: Record<string, Option[]>;
  /** The API's `%field` descriptions, which setFormData() shows as placeholders. */
  placeholders: Record<string, string>;
  /** The answer itself, for what a page reads beside the form's fields. */
  data?: unknown;
}

/** Types without an input, which getFormData() doesn't read. */
const NO_INPUT = new Set([
  "info",
  "info_link",
  "header",
  "subheader",
  "ignore",
  "buttons",
]);

const isSelect = (field: FieldDefinition) =>
  field.type === "dropdown" || field.type === "select_multiple";

/** Every field of the form, in page order: its sections, then each tab's. */
export function fieldsOf(form: FormDefinition): FieldDefinition[] {
  const own = form.sections.flatMap((section) => section.children);
  const tabbed = (form.tabs ?? []).flatMap((tab) =>
    tab.subtabs ? tab.subtabs.flatMap(fieldsOf) : fieldsOf(tab),
  );
  return [...own, ...tabbed];
}

/** `id`'s node in `data`, following its dotted parts as setFormData() does: a part the
 * node lacks is skipped and the next one looked for in the same node (Monit's
 * `monit.general.*` over `{"monit": {...}}`); only the last part must be found. */
function lookup(data: unknown, id: string): unknown {
  let node = data;
  const parts = id.split(".");
  for (const [index, part] of parts.entries()) {
    if (typeof node !== "object" || node === null) return undefined;
    if (!(part in node)) continue;
    const next = (node as Record<string, unknown>)[part];
    if (index === parts.length - 1) return next;
    node = next;
  }
  return undefined;
}

/** A JSON scalar as text; anything else is no text. */
function scalar(value: unknown): string {
  return typeof value === "string"
    ? value
    : typeof value === "number" || typeof value === "boolean"
      ? String(value)
      : "";
}

interface RawOption {
  key?: string;
  value?: unknown;
  selected?: unknown;
  optgroup?: unknown;
}

/** A select's options and its selection, from either of the API's two shapes. */
function selectData(node: unknown): { options: Option[]; selected: string[] } {
  // A list whose first item has a `key` is sorted key/value pairs; any other list is keyed
  // by position, as setFormData() reads it.
  const keyed =
    Array.isArray(node) &&
    (node[0] as RawOption | undefined)?.key !== undefined;
  const entries: [string, RawOption][] = Array.isArray(node)
    ? (node as RawOption[]).map((item, at) => [
        keyed ? String(item.key ?? "") : String(at),
        item,
      ])
    : typeof node === "object" && node !== null
      ? Object.entries(node as Record<string, RawOption>)
      : [];
  const options: Option[] = [];
  const selected: string[] = [];
  for (const [key, item] of entries) {
    const value = decodeEntities(key);
    options.push({
      value,
      label: decodeEntities(scalar(item.value)),
      optgroup: decodeEntities(scalar(item.optgroup)),
    });
    if (String(item.selected) !== "0") selected.push(value);
  }
  return { options, selected };
}

export function fromModel(data: unknown, form: FormDefinition): ModelData {
  const model: ModelData = { values: {}, options: {}, placeholders: {}, data };
  for (const field of fieldsOf(form)) {
    if (["header", "subheader", "ignore", "buttons"].includes(field.type))
      continue;
    const node = lookup(data, field.id);
    if (isSelect(field)) {
      const { options, selected } = selectData(node);
      model.options[field.id] = options;
      // A single select with nothing selected shows its first option, and getFormData()
      // posts that.
      const first = options[0];
      model.values[field.id] =
        field.type === "dropdown" && selected.length === 0 && first
          ? [first.value]
          : selected;
    } else if (field.type === "checkbox") {
      // `node != 0`: "0", "" and nothing are unticked.
      model.values[field.id] = !["", "0"].includes(scalar(node));
    } else if (field.type === "color") {
      const color = typeof node === "string" ? node : "";
      model.values[field.id] = color.startsWith("#") ? color : `#${color}`;
    } else if (field.type === "info" || field.type === "info_link") {
      // As the API sent it (26.7.10's mapDataToFormUI() appends it as markup, so read
      // once): an info field's description in its place when it has one.
      const parts = field.id.split(".");
      const last = parts.pop() ?? "";
      const described = lookup(data, [...parts, `%${last}`].join("."));
      model.values[field.id] =
        field.type === "info" && typeof described === "string"
          ? described
          : scalar(node);
      continue;
    } else {
      model.values[field.id] = decodeEntities(scalar(node));
    }
    const parts = field.id.split(".");
    const last = parts.pop() ?? "";
    const description = lookup(data, [...parts, `%${last}`].join("."));
    if (typeof description === "string")
      model.placeholders[field.id] = decodeEntities(description);
  }
  return model;
}

/** A select's separator: `#<code>` names a character by its code, as getFormData() reads it. */
function separatorOf(field: FieldDefinition): string {
  const separator = field.separator ?? ",";
  return /^#[0-9]{1,3}$/.test(separator)
    ? String.fromCharCode(parseInt(separator.slice(1), 10))
    : separator;
}

export function toModel(
  form: FormDefinition,
  values: Record<string, FieldValue>,
): Record<string, unknown> {
  const data: Record<string, unknown> = {};
  for (const field of fieldsOf(form)) {
    if (NO_INPUT.has(field.type)) continue;
    const parts = field.id.split(".");
    const last = parts.pop() ?? "";
    let node = data;
    for (const part of parts) {
      if (typeof node[part] !== "object" || node[part] === null)
        node[part] = {};
      node = node[part] as Record<string, unknown>;
    }
    const value = values[field.id];
    if (field.type === "checkbox") node[last] = value === true ? "1" : "0";
    else if (Array.isArray(value)) node[last] = value.join(separatorOf(field));
    else if (field.type === "color" && typeof value === "string")
      node[last] = value.startsWith("#") ? value.slice(1) : value;
    else node[last] = typeof value === "string" ? value : "";
  }
  return data;
}
