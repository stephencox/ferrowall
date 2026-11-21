// The rule grids' tree, as filter_rule.volt's and nat_rule.volt's `responseHandler` builds it
// for Tabulator's dataTree: each rule under the bucket of its type (by `prio_group`), and,
// with the tree turned on, under a bucket per run of rules of one category. Buckets fold;
// the rows to draw are the open buckets' contents, each bucket as a row of its own.
import ChevronRightIcon from "@mui/icons-material/ChevronRight";
import ExpandMoreIcon from "@mui/icons-material/ExpandMore";
import Button from "@mui/material/Button";
import type { ReactNode } from "react";
import type { Row } from "./search";

/** One rule type: its priority, its bucket's id and label, and whether it starts open. */
export interface RuleType {
  idx: number;
  uuid: string;
  label: string;
  expanded: boolean;
  /** The type's own icon, drawn before its label. */
  icon?: ReactNode;
}

/** A bucket: the rules (or category buckets) it holds. */
export interface Bucket {
  isGroup: true;
  uuid: string;
  label: string;
  depth: number;
  /** The colours a category bucket shows, from its first rule. */
  category_colors?: unknown;
  icon?: ReactNode;
  children: (Bucket | Row)[];
}

const isBucket = (item: Bucket | Row): item is Bucket => item.isGroup === true;

/** The buckets, as `responseHandler()` makes them: a rule of a type not in `types` is left
 * out; with `byCategory`, a rule with categories goes into a bucket for its run of rules of
 * those categories (`categoryKey` labels it, its `%` description first), automatic rules
 * excepted; empty buckets are dropped. A rule's type is its `prio_group` (the NAT pages), or
 * what `typeOf` reads (the filter rules: `sort_order`'s first digit). */
export function ruleTree(
  rows: Row[],
  types: RuleType[],
  byCategory: boolean,
  categoryKey: string,
  typeOf: (row: Row) => number = (row) => Number(row.prio_group),
): Bucket[] {
  const buckets: Bucket[] = [...types]
    .sort((a, b) => a.idx - b.idx)
    .map((type) => ({
      isGroup: true,
      uuid: type.uuid,
      label: type.label,
      depth: 0,
      icon: type.icon,
      children: [],
    }));
  const indexMap: Record<string, number> = {};
  let lastBucketId: string | null = null;
  for (const row of rows) {
    const type = types.find((found) => found.idx === typeOf(row));
    let bucket = buckets.find((found) => found.uuid === type?.uuid);
    if (!bucket) continue;
    const shown = (value: unknown) =>
      typeof value === "string" || typeof value === "number"
        ? String(value)
        : "";
    const label = shown(row[`%${categoryKey}`]) || shown(row[categoryKey]);
    if (byCategory && row.is_automatic !== true && label !== "") {
      const bucketId = `${bucket.uuid}category${label.replace(/[^a-z0-9]/gi, "")}`;
      indexMap[bucketId] ??= 0;
      if (bucketId !== lastBucketId && lastBucketId !== null)
        indexMap[lastBucketId] = (indexMap[lastBucketId] ?? 0) + 1;
      const id = `${bucketId}${String(indexMap[bucketId])}`;
      let child = bucket.children.find(
        (found): found is Bucket => isBucket(found) && found.uuid === id,
      );
      if (!child) {
        child = {
          isGroup: true,
          uuid: id,
          label,
          depth: 1,
          category_colors: row.category_colors,
          children: [],
        };
        bucket.children.push(child);
      }
      bucket = child;
      lastBucketId = bucketId;
    }
    bucket.children.push(row);
  }
  const prune = (items: (Bucket | Row)[]): (Bucket | Row)[] =>
    items
      .filter((item) => !isBucket(item) || item.children.length > 0)
      .map((item) =>
        isBucket(item) ? { ...item, children: prune(item.children) } : item,
      );
  return prune(buckets) as Bucket[];
}

/** The rows to draw: each bucket, then, when it is open, what it holds. */
export function treeRows(
  buckets: (Bucket | Row)[],
  open: (bucket: Bucket) => boolean,
): Row[] {
  const rows: Row[] = [];
  for (const item of buckets) {
    if (!isBucket(item)) {
      rows.push(item);
      continue;
    }
    rows.push(item as unknown as Row);
    if (open(item)) rows.push(...treeRows(item.children, open));
  }
  return rows;
}

/** A bucket's row: its fold button, named by its label. */
export function BucketRow({
  bucket,
  open,
  onToggle,
  extra,
}: {
  bucket: Bucket;
  open: boolean;
  onToggle: () => void;
  /** What follows the label (a category's colours). */
  extra?: ReactNode;
}) {
  return (
    <Button
      size="small"
      color="inherit"
      aria-label={bucket.label}
      aria-expanded={open}
      onClick={onToggle}
      startIcon={open ? <ExpandMoreIcon /> : <ChevronRightIcon />}
      sx={{ ml: bucket.depth * 3, textTransform: "none", fontWeight: 600 }}
    >
      {bucket.icon} {extra} {bucket.label}
    </Button>
  );
}

/** A row as a bucket, when it is one. */
export function asBucket(row: Row): Bucket | undefined {
  return row.isGroup === true ? (row as unknown as Bucket) : undefined;
}
