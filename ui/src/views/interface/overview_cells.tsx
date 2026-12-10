// What views/OPNsense/Interface/overview.volt draws in its cells: the status plug, the
// interface's name with its key, the VLAN tag, the addresses (a CARP one with its VHID), the
// gateways, the routes (the stock `expand` formatter), and the details dialog's values.
import PowerIcon from "@mui/icons-material/Power";
import Box from "@mui/material/Box";
import Chip from "@mui/material/Chip";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import Tooltip from "@mui/material/Tooltip";
import { Fragment, useState, type ReactNode } from "react";
import type { Row } from "../../grid/search";
import { keyer } from "../../unique";

export const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

/** Lines, each its own row of text. */
export function Lines({ lines }: { lines: string[] }) {
  const lineKey = keyer();
  return (
    <Box sx={{ whiteSpace: "pre-wrap", lineHeight: 1.2 }}>
      {lines.map((line, at) => (
        <Fragment key={lineKey(line)}>
          {line}
          {at < lines.length - 1 && <br />}
        </Fragment>
      ))}
    </Box>
  );
}

/** `status`: the plug, green when up, with the status (and "disabled") as its title; a
 * disabled one uncoloured (26.7.10). */
export function status(row: Row) {
  const shown = `${text(row.status)}${row.enabled ? "" : " (disabled)"}`;
  const color = !row.enabled
    ? "inherit"
    : row.status === "up"
      ? "success"
      : "error";
  return (
    <Tooltip title={shown}>
      <PowerIcon fontSize="small" color={color} aria-label={shown} />
    </Tooltip>
  );
}

/** `interface`: the description, with the key in brackets for an assigned one. */
export function iface(row: Row) {
  const descr = text(row.description);
  return row.identifier ? `${descr} (${text(row.identifier)})` : descr;
}

/** `vlan`: the tag, its kind and parent as its title. */
export function vlan(row: Row) {
  if (!row.vlan_tag) return "";
  const details = (row.vlan ?? {}) as Record<string, unknown>;
  const standard = details.proto === "802.1q" ? "QinQ" : "VLAN";
  const parent = details.parent ? text(details.parent) : "none";
  return (
    <Tooltip title={`${standard} ${text(row.vlan_tag)} / Parent: ${parent}`}>
      <span>{text(row.vlan_tag)}</span>
    </Tooltip>
  );
}

interface Address {
  ipaddr?: string;
  vhid?: string | number;
  status?: string;
  advbase?: string | number;
  advskew?: string | number;
  peer?: string;
  peer6?: string;
}

/** `iterate_ips()`: each address, a CARP one with a `vhid` badge (green when MASTER). */
export function Addresses({ list }: { list: Address[] }) {
  return (
    <Box sx={{ whiteSpace: "normal", lineHeight: 1.2 }}>
      {list.map((ip) => {
        const title = [
          `${text(ip.status)} (freq. ${text(ip.advbase)}/${text(ip.advskew)})`,
          ...(ip.peer ? [text(ip.peer), text(ip.peer6)] : []),
        ];
        return (
          <div key={text(ip.ipaddr)}>
            {`${text(ip.ipaddr)} `}
            {"vhid" in ip && (
              <Tooltip title={<Lines lines={title} />}>
                <Chip
                  size="small"
                  label={`vhid ${text(ip.vhid)}`}
                  color={ip.status === "MASTER" ? "success" : "primary"}
                />
              </Tooltip>
            )}
          </div>
        );
      })}
    </Box>
  );
}

export const addresses = (family: "ipv4" | "ipv6") => (row: Row) =>
  Array.isArray(row[family]) ? (
    <Addresses list={row[family] as Address[]} />
  ) : (
    ""
  );

export const gateways = (row: Row) => (
  <Lines lines={Array.isArray(row.gateways) ? row.gateways.map(text) : []} />
);

/** The stock grid's `expand`: up to ten lines, else the first ten until clicked. */
export function Expand({ value }: { value: unknown }) {
  const [collapsed, setCollapsed] = useState(true);
  const lines =
    typeof value === "string"
      ? value
          .split(",")
          .map((line) => line.trim())
          .filter(Boolean)
      : Array.isArray(value) && value.every((line) => typeof line === "string")
        ? value
        : [];
  if (lines.length <= 10) return <Lines lines={lines} />;
  const shown = collapsed ? [...lines.slice(0, 10), "…"] : lines;
  return (
    <Tooltip title="expand">
      <Box sx={{ cursor: "pointer" }} onClick={() => setCollapsed(!collapsed)}>
        <Lines lines={shown} />
      </Box>
    </Tooltip>
  );
}

/** `format_linerate()`: bits per second in thousands. */
export function lineRate(value: string) {
  const rate = Number(value);
  if (Number.isNaN(rate) || rate <= 0) return "";
  const units = ["", "K", "M", "G", "T", "P", "E", "Z", "Y"];
  const at = Math.floor(Math.log(rate) / Math.log(1000));
  return at > 0
    ? `${(rate / 1000 ** at).toFixed(2)} ${units[at] ?? ""}bit/s`
    : rate.toFixed(2);
}

/** `createTable()`: an object as one row under its keys. */
function Small({ data }: { data: Record<string, unknown> }) {
  const keys = Object.keys(data);
  return (
    <Table size="small">
      <TableHead>
        <TableRow>
          {keys.map((key) => (
            <TableCell key={key}>{key}</TableCell>
          ))}
        </TableRow>
      </TableHead>
      <TableBody>
        <TableRow>
          {keys.map((key) => {
            const value = data[key];
            return (
              <TableCell key={key}>
                {Array.isArray(value) ? (
                  <Lines lines={value.map(text)} />
                ) : (
                  text(value)
                )}
              </TableCell>
            );
          })}
        </TableRow>
      </TableBody>
    </Table>
  );
}

/** A detail's value as the dialog draws it, or `undefined` for one it leaves out (an object
 * holding further objects). */
export function detail(key: string, value: unknown): ReactNode | undefined {
  if (key === "line rate") return lineRate(text(value).split(" ")[0] ?? "");
  if (key === "ipv4" || key === "ipv6")
    return (
      <Addresses list={Array.isArray(value) ? (value as Address[]) : []} />
    );
  if (typeof value === "string" || Array.isArray(value))
    return <Lines lines={value.toString().split(",")} />;
  if (typeof value === "object" && value !== null) {
    const nested = Object.values(value).some(
      (inner) =>
        typeof inner === "object" && inner !== null && !Array.isArray(inner),
    );
    return nested ? undefined : (
      <Small data={value as Record<string, unknown>} />
    );
  }
  return typeof value === "number" || typeof value === "boolean"
    ? String(value)
    : "";
}
