// What the rule pages (Firewall: Rules, and the NAT pages) share: their rows' category tags,
// the alias summaries and the `alias` formatter, and the dialogs' network and port pickers.
import BookmarkIcon from "@mui/icons-material/Bookmark";
import ListIcon from "@mui/icons-material/List";
import IconButton from "@mui/material/IconButton";
import Tooltip from "@mui/material/Tooltip";
import type { ReactNode } from "react";
import type { FieldRenderer } from "../../forms/FormBody";
import { NetworkSelect, type SelectOptions } from "../../forms/NetworkSelect";
import type { FormDefinition, GridColumn } from "../../forms/types";
import type { Row } from "../../grid/search";
import { keyer } from "../../unique";

/** `getUrlHash(name)`: a value of the page's `#name=value&...`, empty without one. */
export function hashParam(name: string): string {
  return new URLSearchParams(window.location.hash.slice(1)).get(name) ?? "";
}

/** The rule pages: the filter rules, or a NAT entry point. */
export type Page = "filter" | "source_nat" | "d_nat" | "one_to_one" | "npt";

export interface Category {
  uuid: string;
  name: string;
  color: string;
  used: number;
}

export interface CategoryColor {
  color?: string;
  name?: string;
}

export const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

/** A rule managed by the page has a uuid; the automatic ones a name of their own. */
export const isRule = (row: Row) => text(row.uuid).includes("-");

/** A row's category tags, each in its colour, named by its category. */
export function CategoryTags({ colors }: { colors: CategoryColor[] }) {
  return (
    <>
      {colors.map((category, at) => (
        <Tooltip
          key={`${category.name ?? ""}-${String(at)}`}
          title={category.name ?? ""}
        >
          <BookmarkIcon
            fontSize="small"
            aria-label={category.name}
            sx={{ color: category.color || undefined, verticalAlign: "middle" }}
          />
        </Tooltip>
      ))}
    </>
  );
}

/** `aliasSummary()`'s tooltip as text: the description (PHP's `<strong>`) in bold, then
 * each item (PHP's `<br/>`-separated) on a line of its own. */
export function AliasSummary({ summary }: { summary: string }) {
  const lines = summary.split("<br/>");
  const bold = /^<strong>(.*)<\/strong>$/.exec(lines[0] ?? "");
  const lineKey = keyer();
  return (
    <span>
      {lines.map((line, at) =>
        at === 0 && bold ? (
          <strong key={lineKey(line)}>{bold[1]}</strong>
        ) : (
          <span key={lineKey(line)}>
            {at > 0 && <br />}
            {line}
          </span>
        ),
      )}
    </span>
  );
}

/** The `alias` formatter: `*` for any, the negation, and each network or port by its
 * label, an alias with its summary and a link to edit it. */
export function aliasCell(
  row: Row,
  column: GridColumn,
  page: Page,
  t: (msgid: string) => string,
): ReactNode {
  const id = column["column-id"];
  const value = row[id];
  // DNAT uses network, the others net; the filter rules replace only "net"
  const not =
    page === "filter"
      ? id.replace("net", "not")
      : id.replace(/network|net/, "not");
  const negated = text(row[not]) === "1" ? "! " : "";
  if (typeof value !== "string") return "";
  if (id === "local-port")
    return text(row["local-port"]) || text(row["destination.port"]) || "*";
  if (page === "source_nat" && id === "target" && value === "")
    return t("Interface address");
  if (!value || value === "any") return `${negated}*`;
  const meta = Array.isArray(row[`alias_meta_${id}`])
    ? (row[`alias_meta_${id}`] as Record<string, unknown>[])
    : [];
  return (
    <>
      {negated}
      {meta.map((info, at) => (
        <span key={`${text(info.value)}-${String(at)}`}>
          {at > 0 && ", "}
          {info.isAlias === true ? (
            <>
              <Tooltip
                title={
                  <AliasSummary
                    summary={
                      text(info.summary) ||
                      text(info.description) ||
                      text(info.value)
                    }
                  />
                }
              >
                <span>{text(info.value)}&nbsp;</span>
              </Tooltip>
              {/* 26.7.10: the alias by its uuid, none for one without (a dynamic alias) */}
              {text(info.uuid) !== "" && (
                <IconButton
                  size="small"
                  component="a"
                  href={`/ui/firewall/alias/index#aliases&edit=${encodeURIComponent(text(info.uuid))}`}
                  title={t("Edit alias")}
                  aria-label={t("Edit alias")}
                >
                  <ListIcon fontSize="inherit" />
                </IconButton>
              )}
            </>
          ) : (
            text(info["%value"])
          )}
        </span>
      ))}
    </>
  );
}

/** The form's `net_selector` and `port_selector` fields, as pickers. */
export function selectorRenderers(
  form: FormDefinition,
  networks: SelectOptions | undefined,
  ports: SelectOptions | undefined,
  page: Page,
  t: (msgid: string) => string,
): Record<string, FieldRenderer> {
  const renderers: Record<string, FieldRenderer> = {};
  for (const section of form.sections)
    for (const field of section.children) {
      const style = typeof field.style === "string" ? field.style : "";
      const network = style.includes("net_selector");
      if (!network && !style.includes("port_selector")) continue;
      const multiple = style.includes("net_selector_multi");
      // local-port in DNAT does not support port ranges
      const options =
        network || field.id !== "rule.local-port" || !ports
          ? network
            ? networks
            : ports
          : { ...ports, single: { label: t("Single port") } };
      const placeholder =
        page === "source_nat" && field.id === "rule.target"
          ? t("Interface address")
          : undefined;
      renderers[field.id] = ({ value, onChange }) => (
        <NetworkSelect
          options={options}
          value={typeof value === "string" ? value : ""}
          multiple={multiple}
          label={field.label}
          placeholder={placeholder}
          onChange={(next) => onChange(field.id, next)}
        />
      );
    }
  return renderers;
}
