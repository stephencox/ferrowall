// views/OPNsense/Dnsmasq/leases.volt: Services: Dnsmasq DNS & DHCP: Leases. configd's
// leases with the interface filter (the interfaces the answers named) and the IPv4/IPv6
// filter, posted as `selected_interfaces` and `selected_protocol`; each lease's Add
// Reservation (Settings' Hosts with its address, client ID, MAC and name) or Find
// Reservation (searching its client ID, else its MAC).
import AddIcon from "@mui/icons-material/Add";
import SearchIcon from "@mui/icons-material/Search";
import IconButton from "@mui/material/IconButton";
import NativeSelect from "@mui/material/NativeSelect";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import { useCallback, useState } from "react";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row, SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";
import { hashParam } from "../firewall/rules_common";

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

function leaseGrid(t: (text: string) => string): FormGrid {
  const column = (
    id: string,
    label: string,
    formatter?: string,
    identifier = false,
    sortable = true,
  ) => ({
    "column-id": id,
    label,
    type: "string",
    visible: "true",
    sortable: sortable ? "true" : "false",
    identifier: identifier ? "true" : "false",
    ...(formatter ? { formatter } : {}),
  });
  return {
    edit_dialog_id: "",
    table_id: "grid-leases",
    fields: [
      column("if_descr", t("Interface")),
      column("sort_address", t("IP Address"), "addressformatter", true),
      column("sort_hwaddr", t("MAC Address"), "macformatter"),
      column("iaid", t("IAID")),
      column("sort_client_id", t("DUID"), "duidformatter"),
      column("expire", t("Expire"), "timestamp"),
      column("hostname", t("Hostname")),
      column("lease_type", t("Lease Type"), "reservation"),
      column("commands", t("Commands"), "commands", false, false),
    ],
  };
}

/** `moment.unix(value).local().format('YYYY-MM-DD HH:mm:ss')`. */
function timestamp(value: unknown): string {
  const date = new Date(Number(value) * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

/** The commands formatter's link. */
function reservationLink(row: Row) {
  const base = "/ui/dnsmasq/settings#hosts";
  const reserved = Array.isArray(row.is_reserved)
    ? (row.is_reserved as string[])
    : [];
  const clientId = text(row.client_id);
  if (reserved.length > 0) {
    const key =
      reserved.includes("client_id") && clientId ? clientId : text(row.hwaddr);
    return { found: true, href: `${base}&search=${encodeURIComponent(key)}` };
  }
  const params: Record<string, string> = { ip: text(row.address) };
  if (clientId.includes(":")) params.client_id = clientId;
  if (text(row.hwaddr)) params.hwaddr = text(row.hwaddr);
  const hostname = text(row.hostname);
  if (hostname && !hostname.includes("*")) params.host = hostname;
  return {
    found: false,
    href: `${base}?${new URLSearchParams(params).toString()}`,
  };
}

export function DnsmasqLeases() {
  const t = useTranslations();
  const [interfaces, setInterfaces] = useState<[string, string][]>([]);
  const [chosen, setChosen] = useState<string[]>([]);
  const [protocol, setProtocol] = useState("");
  const [reload, setReload] = useState(0);
  const [phrase] = useState(() => hashParam("search"));
  // Stable while the filters are: a new handler would search again.
  const withFilters = useCallback(
    (request: SearchRequest) => ({
      ...request,
      selected_interfaces: chosen,
      selected_protocol: protocol,
    }),
    [chosen, protocol],
  );
  const overflow = (value: unknown) => (
    <span style={{ whiteSpace: "normal", wordBreak: "break-word" }}>
      {text(value)}
    </span>
  );
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="dnsmasq" />
      </Stack>
      <Stack direction="row" spacing={1} sx={{ justifyContent: "flex-end" }}>
        <TextField
          select
          size="small"
          label={t("All Interfaces")}
          value={chosen}
          sx={{ minWidth: 200 }}
          slotProps={{
            select: { multiple: true, native: true },
            inputLabel: { shrink: true },
          }}
          onChange={(event) => {
            const select = event.target as unknown as HTMLSelectElement;
            setChosen(
              [...select.selectedOptions].map((option) => option.value),
            );
            setReload((count) => count + 1);
          }}
        >
          {interfaces.map(([name, descr]) => (
            <option key={name} value={name}>
              {descr}
            </option>
          ))}
        </TextField>
        <NativeSelect
          value={protocol}
          inputProps={{ "aria-label": t("IPv4/IPv6") }}
          onChange={(event) => {
            setProtocol(event.target.value);
            setReload((count) => count + 1);
          }}
        >
          <option value="">{t("IPv4/IPv6")}</option>
          <option value="ipv4">{t("IPv4")}</option>
          <option value="ipv6">{t("IPv6")}</option>
        </NativeSelect>
      </Stack>
      <ModelGrid
        grid={leaseGrid(t)}
        endpoints={{ search: "/api/dnsmasq/leases/search/", get: "" }}
        select={false}
        reload={reload}
        initialPhrase={phrase}
        requestHandler={withFilters}
        onResult={(answer) => {
          const found = answer.interfaces;
          if (found && typeof found === "object" && !Array.isArray(found))
            setInterfaces((known) => {
              const next = [...known];
              for (const [name, descr] of Object.entries(
                found as Record<string, string>,
              ))
                if (!next.some(([key]) => key === name))
                  next.push([name, descr]);
              return next.length === known.length ? known : next;
            });
        }}
        formatters={{
          addressformatter: (row) => overflow(row.address),
          duidformatter: (row) => overflow(row.client_id),
          macformatter: (row) => (
            <>
              {overflow(row.hwaddr)}
              {text(row.mac_info) !== "" && (
                <>
                  <br />
                  <small>
                    <i>{text(row.mac_info)}</i>
                  </small>
                </>
              )}
            </>
          ),
          timestamp: (row, column) => timestamp(row[column["column-id"]]),
          reservation: (row) =>
            Array.isArray(row.is_reserved) && row.is_reserved.length > 0
              ? t("static")
              : t("dynamic"),
          commands: (row) => {
            const link = reservationLink(row);
            const label = link.found
              ? t("Find Reservation")
              : t("Add Reservation");
            return (
              <IconButton
                size="small"
                component="a"
                href={link.href}
                aria-label={label}
                title={label}
              >
                {link.found ? (
                  <SearchIcon fontSize="small" />
                ) : (
                  <AddIcon fontSize="small" />
                )}
              </IconButton>
            );
          },
        }}
      />
    </Stack>
  );
}
