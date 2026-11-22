// views/OPNsense/OpenVPN/cso.volt: VPN: OpenVPN: Client Specific Overrides, the overrides
// grid over dialogCSO. `tunnel` shows the IPv4 and IPv6 tunnel networks, one per line.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";

const API = "/api/openvpn/client_overwrites/";

/** The `tunnel` formatter: the row's tunnel networks, IPv4 first, one per line. */
export function tunnel(row: Row) {
  const networks = [row.tunnel_network, row.tunnel_networkv6].filter(
    (network): network is string =>
      typeof network === "string" && network !== "",
  );
  return <Box sx={{ whiteSpace: "pre-line" }}>{networks.join("\n")}</Box>;
}

export function OpenVpnClientOverwrites() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "OpenVPN", "dialogCSO");
  const grid = useFormGrid("OPNsense", "OpenVPN", "dialogCSO", "dialogCSO");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  return (
    <Stack spacing={2}>
      <Tabs value={0}>
        <Tab label={t("Overwrites")} />
      </Tabs>
      <ModelGrid
        grid={grid}
        dialog={dialog}
        title={t("Edit CSO")}
        formatters={{ tunnel }}
        endpoints={{
          search: `${API}search/`,
          get: `${API}get/`,
          add: `${API}add/`,
          set: `${API}set/`,
          del: `${API}del/`,
          toggle: `${API}toggle/`,
        }}
      />
    </Stack>
  );
}
