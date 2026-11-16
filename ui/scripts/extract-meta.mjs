// Reads OPNsense core's own menu, form and model XML and writes the UI metadata
// the React shell renders from: menu tree, form fields (label, help, type,
// advanced), and model facts (options, defaults, masks) joined onto each field.
//
//   node scripts/extract-meta.mjs [/path/to/opnsense-core] > src/generated/meta.json
import { readdirSync, readFileSync, statSync, writeFileSync, mkdirSync } from "node:fs";
import { join, relative, dirname, basename } from "node:path";
import { XMLParser } from "fast-xml-parser";

const core = process.argv[2] || "/tmp/opnsense-core";
const app = join(core, "src/opnsense/mvc/app");
const out = new URL("../src/generated/meta.json", import.meta.url).pathname;

const ordered = new XMLParser({ preserveOrder: true, ignoreAttributes: false, attributeNamePrefix: "", trimValues: true });
const plain = new XMLParser({ ignoreAttributes: false, attributeNamePrefix: "@", trimValues: true, parseTagValue: false });

function walk(dir, test, acc = []) {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) walk(full, test, acc);
    else if (test(full)) acc.push(full);
  }
  return acc;
}

const tidy = (text) => (text == null ? "" : String(text).replace(/\s+/g, " ").trim());

// ---------- menu ----------
function menuNodes(list) {
  const nodes = [];
  for (const entry of list) {
    const tag = Object.keys(entry).find((key) => key !== ":@" && key !== "#text");
    if (!tag) continue;
    const attrs = entry[":@"] || {};
    if (attrs.visibility === "hidden") continue;
    nodes.push({
      key: tag,
      name: attrs.VisibleName || tag.replace(/([a-z])([A-Z])/g, "$1 $2"),
      order: attrs.order != null ? Number(attrs.order) : undefined,
      url: attrs.url,
      icon: attrs.cssClass ? attrs.cssClass.split(/\s+/).find((c) => c.startsWith("fa-") && c !== "fa-fw") : undefined,
      children: menuNodes(entry[tag] || []),
    });
  }
  return nodes;
}

function mergeMenu(into, nodes) {
  for (const node of nodes) {
    const found = into.find((item) => item.key === node.key);
    if (!found) {
      into.push(node);
      continue;
    }
    found.order ??= node.order;
    found.url ??= node.url;
    found.icon ??= node.icon;
    if (node.name !== node.key) found.name = node.name;
    mergeMenu(found.children, node.children);
  }
}

function sortMenu(nodes) {
  nodes.forEach((node, index) => (node.seen = index));
  nodes.sort((a, b) => (a.order ?? 1e6) - (b.order ?? 1e6) || a.seen - b.seen);
  for (const node of nodes) {
    delete node.seen;
    sortMenu(node.children);
    if (!node.children.length) delete node.children;
  }
  return nodes;
}

const menu = [];
for (const file of walk(join(app, "models"), (f) => basename(f) === "Menu.xml").sort()) {
  const doc = ordered.parse(readFileSync(file, "utf8"));
  const root = doc.find((entry) => entry.menu);
  if (root) mergeMenu(menu, menuNodes(root.menu));
}
sortMenu(menu);

// ---------- models ----------
const asList = (value) => (value == null ? [] : Array.isArray(value) ? value : [value]);

function optionList(node) {
  const values = node?.OptionValues;
  if (!values || typeof values !== "object") return undefined;
  const options = [];
  for (const [key, raw] of Object.entries(values)) {
    for (const item of asList(raw)) {
      if (item && typeof item === "object") {
        const label = item["#text"] ?? item["@value"] ?? key;
        options.push([item["@value"] ?? key, tidy(label)]);
      } else {
        options.push([key, tidy(item)]);
      }
    }
  }
  return options.length ? options : undefined;
}

function modelFields(node, prefix, acc) {
  for (const [key, child] of Object.entries(node)) {
    if (key.startsWith("@") || key === "#text") continue;
    for (const item of asList(child)) {
      if (!item || typeof item !== "object") continue;
      const path = prefix ? `${prefix}.${key}` : key;
      const type = item["@type"];
      if (type && type !== "ArrayField" && !type.endsWith("ContainerField")) {
        acc[path] = {
          type: type.replace(/^\.\\/, ""),
          options: optionList(item),
          default: item.Default != null ? String(item.Default) : undefined,
          required: item.Required === "Y" || undefined,
          multiple: item.Multiple === "Y" || undefined,
          mask: typeof item.Mask === "string" ? item.Mask : undefined,
          message: item.ValidationMessage ? tidy(item.ValidationMessage) : undefined,
          min: item.MinimumValue,
          max: item.MaximumValue,
        };
      } else {
        modelFields(item, path, acc);
      }
    }
  }
  return acc;
}

const models = {};
for (const file of walk(join(app, "models/OPNsense"), (f) => f.endsWith(".xml") && !/\/(Menu|ACL|FieldTypes)\//.test(f))) {
  let doc;
  try {
    doc = plain.parse(readFileSync(file, "utf8"));
  } catch {
    continue;
  }
  if (!doc.model?.items) continue;
  const module = relative(join(app, "models/OPNsense"), file).split("/")[0];
  (models[module] ??= []).push(modelFields(doc.model.items, "", {}));
}

function modelFact(module, id) {
  const rest = id.split(".").slice(1).join(".");
  const pools = [models[module] || [], ...Object.entries(models).filter(([m]) => m !== module).map(([, v]) => v)];
  for (const pool of pools) {
    for (const fields of pool) {
      for (const [path, fact] of Object.entries(fields)) {
        if (path === id || path.endsWith(`.${id}`)) return fact;
      }
    }
    for (const fields of pool) {
      if (fields[rest]) return fields[rest];
      for (const [path, fact] of Object.entries(fields)) if (rest && path.endsWith(`.${rest}`)) return fact;
    }
  }
  return undefined;
}

// ---------- forms ----------
const forms = {};
for (const file of walk(join(app, "controllers/OPNsense"), (f) => f.endsWith(".xml") && f.includes("/forms/"))) {
  let doc;
  try {
    doc = plain.parse(readFileSync(file, "utf8"));
  } catch {
    continue;
  }
  const module = relative(join(app, "controllers/OPNsense"), file).split("/")[0];
  const fields = [];
  for (const field of asList(doc.form?.field)) {
    const type = tidy(field.type);
    if (type === "ignore" || type === "hidden" || type === "buttons") continue;
    if (type === "header" || type === "subheader") {
      fields.push({ header: tidy(field.label), advanced: field.advanced === "true" || undefined });
      continue;
    }
    if (!field.id) continue;
    const id = tidy(field.id);
    const fact = modelFact(module, id) || {};
    const grid = field.grid_view && typeof field.grid_view === "object" ? field.grid_view : undefined;
    fields.push({
      id,
      label: tidy(field.label) || id.split(".").pop(),
      type,
      help: tidy(field.help) || undefined,
      hint: tidy(field.hint) || undefined,
      advanced: field.advanced === "true" || undefined,
      model: fact.type,
      options: fact.options,
      multiple: fact.multiple || type === "select_multiple" || undefined,
      required: fact.required,
      default: fact.default,
      mask: fact.mask,
      message: fact.message,
      grid: grid
        ? { visible: grid.visible !== "false" && grid.ignore !== "true", type: grid.type, formatter: grid.formatter, sequence: grid.sequence ? Number(grid.sequence) : undefined }
        : undefined,
    });
  }
  if (fields.length) forms[`${module}/${basename(file, ".xml")}`] = fields;
}

// ---------- recorded fixtures ----------
// Status reads that opn-api answers from fixtures/status/*.json rather than
// this host. The UI tags those panels so a demo never passes them off as live.
const live = new Set(["/api/diagnostics/system/system_information", "/api/diagnostics/system/system_time", "/api/core/dashboard/get_dashboard"]);
const fixtures = [];
try {
  const lib = readFileSync(new URL("../../crates/opn-api/src/lib.rs", import.meta.url), "utf8");
  const start = lib.indexOf("fn fixture_status(");
  const body = lib.slice(start, lib.indexOf("\n}\n", start));
  for (const match of body.matchAll(/\("([a-z_0-9]+)", "([a-z_0-9]+)", "([a-z_0-9]+)"\)/g)) {
    const url = `/api/${match[1]}/${match[2]}/${match[3]}`;
    if (!live.has(url)) fixtures.push(url);
  }
} catch {
  // Building the UI outside this tree: no fixture list, nothing is tagged.
}

mkdirSync(dirname(out), { recursive: true });
const json = JSON.stringify({ source: "opnsense/core", menu, forms, fixtures },(key, value) => (value === undefined ? undefined : value));
writeFileSync(out, json);
console.error(`menu ${menu.length} top-level, forms ${Object.keys(forms).length}, models ${Object.values(models).flat().length}, ${(json.length / 1024).toFixed(0)} KiB -> ${out}`);
