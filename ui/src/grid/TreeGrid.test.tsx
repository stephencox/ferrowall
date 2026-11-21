import { expect, test } from "vitest";
import { recording } from "../test/recorded";
import type { Row } from "./search";
import { ruleTree, treeRows, type Bucket, type RuleType } from "./TreeGrid";

const TYPES: RuleType[] = [
  {
    idx: 0,
    uuid: "auto0",
    label: "Automatically generated rules",
    expanded: false,
  },
  { idx: 2, uuid: "floating", label: "Floating rules", expanded: true },
  { idx: 3, uuid: "group", label: "Group rules", expanded: true },
  { idx: 4, uuid: "interface", label: "Interface rules", expanded: true },
  {
    idx: 5,
    uuid: "auto1",
    label: "Automatically generated rules",
    expanded: false,
  },
];

/** The filter rules' type: the first digit of `sort_order`. */
const typeOf = (row: Row) =>
  Number((typeof row.sort_order === "string" ? row.sort_order : "").charAt(0));

const rows = (
  JSON.parse(recording("firewall_filter_search_all").body) as { rows: Row[] }
).rows;

const isBucket = (item: Bucket | Row): item is Bucket => item.isGroup === true;

test("the rules tree buckets by type, then category", () => {
  const plain = ruleTree(rows, TYPES, false, "categories", typeOf);
  // Empty types are dropped; every rule sits right under its type.
  expect(plain.map((bucket) => bucket.uuid)).toEqual([
    "auto0",
    "floating",
    "group",
    "interface",
  ]);
  const interfaceRules = plain.find((bucket) => bucket.uuid === "interface");
  expect(interfaceRules?.children.every((item) => !isBucket(item))).toBe(true);

  const folded = ruleTree(rows, TYPES, true, "categories", typeOf);
  const byCategory = folded.find((bucket) => bucket.uuid === "interface");
  const folder = byCategory?.children.find(isBucket);
  expect(folder?.label).toBe("lab_cat");
  expect(folder?.children.map((rule) => (rule as Row).description)).toEqual([
    "lab_pass",
  ]);
  // Automatic rules never go into folders.
  const automatic = folded.find((bucket) => bucket.uuid === "auto0");
  expect(automatic?.children.some(isBucket)).toBe(false);

  // Only open buckets show what they hold.
  const shown = treeRows(folded, (bucket) => bucket.uuid !== "auto0");
  expect(
    shown.some(
      (row) => row.description === "Default deny / state violation rule",
    ),
  ).toBe(false);
  expect(shown.some((row) => row.description === "lab_pass")).toBe(true);
});
