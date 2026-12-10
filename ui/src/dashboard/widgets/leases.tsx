// What Dnsmasq's and Kea's lease widgets share (DnsmasqLeases.js and KeaLeases.js are the
// same script but for their sources): the leases-to-show option, each lease as its host
// (`*` or none reads N/A) with the laptop icon titled by its MAC and its address linked to
// the leases page, and the message linked where stock links it.
import LaptopIcon from "@mui/icons-material/Laptop";
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import Stack from "@mui/material/Stack";
import { decodeEntities } from "../../html";
import type { LeftRow } from "../TableWidget";
import type { WidgetOption } from "../Widget";

export type Lease = Record<string, unknown>;

export function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

export function leaseOptions(
  translations: Record<string, string>,
): Record<string, WidgetOption> {
  return {
    leasesToShow: {
      title: translations.leasesselect,
      type: "select",
      options: ["2", "5", "10", "20", "30", "40", "50"].map((value) => ({
        value,
        label: value,
      })),
      default: "2",
    },
  };
}

/** `parseInt(config.leasesToShow ?? '2', 10) || 2`. */
export function leasesToShow(config: Record<string, unknown>): number {
  return Number.parseInt(text(config.leasesToShow ?? "2"), 10) || 2;
}

export function message(text: string | undefined, href: string) {
  return (
    <Box>
      <Link href={href}>{text}</Link>
    </Box>
  );
}

/** A lease's identity: its address and MAC (a key for its row, made unique by `key`). */
export function leaseKey(lease: Lease): string {
  return `${text(lease.address)} ${text(lease.hwaddr)}`;
}

/** A lease's row: its host with the MAC as the icon's title, its address linked. */
export function leaseRow(
  lease: Lease,
  notAvailable: string,
  href: string,
  key: string,
): LeftRow {
  const hostname = text(lease.hostname);
  const address = text(lease.address) || notAvailable;
  return {
    key,
    head: (
      <Stack direction="row" spacing={0.5} sx={{ alignItems: "center" }}>
        <LaptopIcon
          color="primary"
          titleAccess={text(lease.hwaddr) || notAvailable}
          sx={{ fontSize: 16 }}
        />
        <b>{hostname === "*" || hostname === "" ? notAvailable : hostname}</b>
      </Stack>
    ),
    value: (
      <Link href={`${href}#search=${encodeURIComponent(address)}`}>
        {address}
      </Link>
    ),
  };
}
