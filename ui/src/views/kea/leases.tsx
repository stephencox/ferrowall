// views/OPNsense/Kea/leases4.volt and leases6.volt: Services: Kea DHCP: Leases DHCPv4 /
// DHCPv6. configd's leases grouped by interface, the interface filter (the interfaces the
// answers named, posted as `selected_interfaces`), each lease's Add Reservation by each
// identifier it has (26.7.11: the family's Reservations tab with the lease's subnet, address,
// host name and that one identifier) or Find Reservation (searching what holds it) and Delete
// Lease (`del_lease/<address>`), and Delete for the selected ones.
import AddIcon from "@mui/icons-material/Add";
import AddBoxIcon from "@mui/icons-material/AddBox";
import DeleteIcon from "@mui/icons-material/Delete";
import SearchIcon from "@mui/icons-material/Search";
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import IconButton from "@mui/material/IconButton";
import ListItemText from "@mui/material/ListItemText";
import MenuItem from "@mui/material/MenuItem";
import Select from "@mui/material/Select";
import Stack from "@mui/material/Stack";
import { useCallback, useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row, SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { hashParam } from "../firewall/rules_common";
import type { Family } from "./dhcp";
import { groupedBy, groupHeading } from "./grouped";
import { KeaService } from "./shared";

/** The volt's columns, by family. */
function leaseGrid(t: (text: string) => string, family: Family): FormGrid {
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
  const v6 = family === "v6";
  return {
    edit_dialog_id: "",
    table_id: "grid-leases",
    fields: [
      column("if_descr", t("Interface")),
      column("sort_address", t("IP Address"), "addressformatter", true),
      ...(v6
        ? [
            column("prefix_len", t("Length")),
            column("type", t("Type")),
            column("sort_duid", t("DUID"), "duidformatter"),
            column("iaid", t("IAID")),
          ]
        : []),
      column("sort_hwaddr", t("MAC Address"), "macformatter"),
      ...(v6
        ? []
        : [column("sort_client_id", t("Client ID"), "clientidformatter")]),
      column("valid_lifetime", t("Lifetime")),
      column("expire", t("Expire"), "timestamp"),
      column("hostname", t("Hostname")),
      column("state", t("State"), "state"),
      column("lease_type", t("Lease Type"), "reservation"),
      column("commands", t("Commands"), "commands", false, false),
    ],
  };
}

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

/** `moment.unix(value).local().format('YYYY-MM-DD HH:mm:ss')`. */
function timestamp(value: unknown): string {
  const date = new Date(Number(value) * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

/** A command link: its title, target and icon. */
interface Link {
  title: string;
  href: string;
  icon: "search" | "plus" | "plus-square";
}

/** The commands formatter's links: Find Reservation for a reserved lease (searching its
 * client ID or DUID, else its MAC), else (26.7.11) one Add Reservation per identifier the
 * lease has (a reservation matches on exactly one), each with the lease's subnet, address and
 * host name. The titles are untranslated msgids. */
function reservationLinks(row: Row, family: Family): Link[] {
  const base = `/ui/kea/dhcp/${family}#reservations`;
  const reserved = Array.isArray(row.is_reserved)
    ? (row.is_reserved as string[])
    : [];
  if (reserved.length > 0) {
    const own = family === "v4" ? "client_id" : "duid";
    const search = reserved.includes(own)
      ? text(row[own])
      : reserved.includes("hwaddr")
        ? text(row.hwaddr)
        : "";
    return [
      {
        title: "Find Reservation",
        href: `${base}&search=${encodeURIComponent(search)}`,
        icon: "search",
      },
    ];
  }
  const address = text(row.address);
  const prefix = row.type === "IA_PD";
  const params: Record<string, string> =
    family === "v4"
      ? {
          subnet_uuid: text(row.subnet_uuid),
          ip_address: address,
          hostname: text(row.hostname),
        }
      : {
          subnet_uuid: text(row.subnet_uuid),
          ip_address: prefix ? "" : address,
          prefix: prefix
            ? `${address}/${parseInt(text(row.prefix_len), 10)}`
            : "",
          hostname: text(row.hostname),
        };
  const identifiers: [string, string, Link["icon"], string][] =
    family === "v4"
      ? [
          [
            "hw_address",
            text(row.hwaddr),
            "plus",
            "Add Reservation by MAC Address",
          ],
          [
            "client_id",
            text(row.client_id),
            "plus-square",
            "Add Reservation by Client ID",
          ],
        ]
      : [
          ["duid", text(row.duid), "plus-square", "Add Reservation by DUID"],
          [
            "hw_address",
            text(row.hwaddr),
            "plus",
            "Add Reservation by MAC Address",
          ],
        ];
  return identifiers
    .filter(([, value]) => value !== "")
    .map(([param, value, icon, title]) => ({
      title,
      href: `${base}?${new URLSearchParams({ ...params, [param]: value }).toString()}`,
      icon,
    }));
}

export function KeaLeases({ family }: { family: Family }) {
  const t = useTranslations();
  const api = `/api/kea/leases${family === "v4" ? "4" : "6"}/`;
  const [interfaces, setInterfaces] = useState<[string, string][]>([]);
  const [chosen, setChosen] = useState<string[]>([]);
  // One handler while the interfaces chosen stay: a new one is a new search, and an answer
  // can set `interfaces`.
  const withInterfaces = useCallback(
    (request: SearchRequest) => ({ ...request, selected_interfaces: chosen }),
    [chosen],
  );
  const [reload, setReload] = useState(0);
  const [removing, setRemoving] = useState<string[]>();
  const [selected, setSelected] = useState<string[]>([]);
  const [failure, setFailure] = useState<string>();
  const [phrase] = useState(() => hashParam("search"));
  const states: Record<string, string> = {
    "0": t("assigned"),
    "1": t("declined"),
    "2": t("expired reclaimed"),
    "3": t("released"),
    "4": t("registered"),
  };
  const remove = async (addresses: string[]) => {
    setRemoving(undefined);
    setFailure(undefined);
    try {
      // command_delete_selected(): one call per lease.
      for (const address of addresses)
        await call("POST", `${api}del_lease/${address}`, {});
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setReload((count) => count + 1);
    }
  };
  const overflow = (value: unknown) => (
    <span style={{ whiteSpace: "normal", wordBreak: "break-word" }}>
      {text(value)}
    </span>
  );
  return (
    <Stack spacing={2}>
      <KeaService />
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <Select
          multiple
          size="small"
          displayEmpty
          value={chosen}
          onChange={(event) => {
            const value = event.target.value;
            setChosen(typeof value === "string" ? value.split(",") : value);
            setReload((count) => count + 1);
          }}
          renderValue={(values) =>
            values.length === 0
              ? t("All Interfaces")
              : values
                  .map(
                    (name) =>
                      interfaces.find(([key]) => key === name)?.[1] ?? name,
                  )
                  .join(", ")
          }
          inputProps={{ "aria-label": t("All Interfaces") }}
        >
          {interfaces.map(([name, descr]) => (
            <MenuItem key={name} value={name}>
              <Checkbox checked={chosen.includes(name)} />
              <ListItemText primary={descr} />
            </MenuItem>
          ))}
        </Select>
      </Stack>
      {failure && <Alert severity="error">{failure}</Alert>}
      <ModelGrid
        grid={leaseGrid(t, family)}
        endpoints={{ search: `${api}search/`, get: "" }}
        datakey="address"
        reload={reload}
        initialPhrase={phrase}
        onSelect={setSelected}
        requestHandler={withInterfaces}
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
        rows={(rows) => groupedBy("if_descr", rows)}
        groupRow={(row) => groupHeading(row, t("Any"), true)}
        formatters={{
          addressformatter: (row) => overflow(row.address),
          clientidformatter: (row) => overflow(row.client_id),
          duidformatter: (row) => overflow(row.duid),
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
          state: (row) => states[text(row.state)] ?? text(row.state),
          commands: (row) => {
            const links = reservationLinks(row, family);
            return (
              <Stack direction="row">
                {links.map((link) => (
                  <IconButton
                    key={link.title}
                    size="small"
                    component="a"
                    href={link.href}
                    aria-label={t(link.title)}
                    title={t(link.title)}
                  >
                    {link.icon === "search" ? (
                      <SearchIcon fontSize="small" />
                    ) : link.icon === "plus-square" ? (
                      <AddBoxIcon fontSize="small" />
                    ) : (
                      <AddIcon fontSize="small" />
                    )}
                  </IconButton>
                ))}
                <IconButton
                  size="small"
                  aria-label={t("Delete Lease")}
                  title={t("Delete Lease")}
                  onClick={() => setRemoving([text(row.address)])}
                >
                  <DeleteIcon fontSize="small" />
                </IconButton>
              </Stack>
            );
          },
        }}
        actions={
          <IconButton
            size="small"
            aria-label={t("Delete")}
            disabled={selected.length === 0}
            onClick={() => setRemoving(selected)}
          >
            <DeleteIcon fontSize="small" />
          </IconButton>
        }
      />
      <Dialog
        open={removing !== undefined}
        onClose={() => setRemoving(undefined)}
      >
        <DialogContent>{t("Remove selected item?")}</DialogContent>
        <DialogActions>
          <Button onClick={() => setRemoving(undefined)}>{t("Cancel")}</Button>
          <Button color="error" onClick={() => void remove(removing ?? [])}>
            {t("Yes")}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}

export function KeaLeasesV4() {
  return <KeaLeases family="v4" />;
}

export function KeaLeasesV6() {
  return <KeaLeases family="v6" />;
}
