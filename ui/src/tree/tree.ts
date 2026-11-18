// opnsense-treeview.js: a JSON answer as a tree, and a node's children as a table.

export interface TreeNode {
  name: string;
  id: string;
  value?: unknown;
  children?: TreeNode[];
}

/** A leaf's value as text: what JSON gives a leaf is a string, number, boolean or null. */
export function leafText(value: unknown): string {
  return typeof value === "string" ||
    typeof value === "number" ||
    typeof value === "boolean"
    ? String(value)
    : "";
}

/** List items are named by these, the first they have. */
const NODE_NAME_KEYS = ["name", "interface-name"];

/** `dict_to_tree()`. */
export function dictToTree(node: unknown, path = ""): TreeNode[] {
  if (node === null || typeof node !== "object") return [];
  const prefix = path === "" ? "" : `${path}.`;
  return Object.entries(node as Record<string, unknown>).map(([key, value]) => {
    const id = prefix + key;
    if (value !== null && typeof value === "object") {
      let name = key;
      if (/^(0|[1-9]\d*)$/.test(key)) {
        const found = NODE_NAME_KEYS.map(
          (field) => (value as Record<string, unknown>)[field],
        ).find((named) => named !== undefined);
        if (found !== undefined) name = leafText(found);
      }
      return { name, id, children: dictToTree(value, id) };
    }
    return { name: key, value, id };
  });
}

export interface Table {
  /** Column headings after the id column; empty for a name and value table. */
  fields: string[];
  rows: string[][];
}

const text = leafText;

/** `treeview_node_to_table()`: `undefined` for a node without children. */
export function nodeToTable(node: TreeNode): Table | undefined {
  const data = node.children;
  if (!data || data.length === 0) return undefined;
  if (data[0]?.children) {
    // The leaf fields of each child, in the order they first appear.
    const order = new Map<string, number>();
    const records = data.map((child) => {
      const record = new Map<string, unknown>();
      (child.children ?? []).forEach((field, at) => {
        if (field.children) return;
        if (!order.has(field.name)) order.set(field.name, at);
        record.set(field.name, field.value);
      });
      return { id: child.id, record };
    });
    if (order.size > 0) {
      const fields = [...order]
        .sort(([, a], [, b]) => a - b)
        .map(([name]) => name);
      return {
        fields,
        rows: records.map(({ id, record }) => [
          id,
          ...fields.map((field) => text(record.get(field))),
        ]),
      };
    }
  }
  return {
    fields: [],
    rows: data.map((child) => [child.name, text(child.value)]),
  };
}

/** The ids of every node, depth first, with their parents' ids. */
export function walk(
  nodes: TreeNode[],
  visit: (node: TreeNode, parents: string[]) => void,
  parents: string[] = [],
) {
  for (const node of nodes) {
    visit(node, parents);
    if (node.children) walk(node.children, visit, [...parents, node.id]);
  }
}
