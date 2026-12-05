// views/OPNsense/DHCRelay/relay.volt: Services: DHCRelay. The Destinations grid over
// dialogDest, the Relays grid over dialogRelay with the page's own Status column (a
// `statusled` after Enabled, from the search's `status`), and Apply
// (`dhcrelay/service/reconfigure`, then the relays searched again).
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { useState } from "react";
import type { FormGrid } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const SETTINGS = "/api/dhcrelay/settings/";

/** The relays' grid with the volt's Status column after Enabled (or last, without one). */
export function withStatus(grid: FormGrid, label: string): FormGrid {
  const status = {
    "column-id": "status",
    label,
    type: "string",
    visible: "true",
    sortable: "true",
    identifier: "false",
    formatter: "statusled",
    width: "6em",
  };
  const at = grid.fields.findIndex((field) => field["column-id"] === "enabled");
  const fields = [...grid.fields];
  fields.splice(at < 0 ? fields.length : at + 1, 0, status);
  return { ...grid, fields };
}

function Heading({ text }: { text: string }) {
  return (
    <Typography sx={{ fontWeight: 800, fontStyle: "italic" }}>
      {text}
    </Typography>
  );
}

export function DhcrelayRelay() {
  const t = useTranslations();
  const relayDialog = useForm("OPNsense", "DHCRelay", "dialogRelay");
  const relayGrid = useFormGrid(
    "OPNsense",
    "DHCRelay",
    "dialogRelay",
    "dialogRelay",
  );
  const destDialog = useForm("OPNsense", "DHCRelay", "dialogDest");
  const destGrid = useFormGrid(
    "OPNsense",
    "DHCRelay",
    "dialogDest",
    "dialogDest",
  );
  const [applied, setApplied] = useState(0);
  const failed = [relayDialog, relayGrid, destDialog, destGrid].find(
    (found) => found instanceof Error,
  );
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (
    !relayDialog ||
    !relayGrid ||
    !destDialog ||
    !destGrid ||
    relayDialog instanceof Error ||
    relayGrid instanceof Error ||
    destDialog instanceof Error ||
    destGrid instanceof Error
  )
    return <LinearProgress />;
  return (
    <Stack spacing={2}>
      <ModelGrid
        grid={destGrid}
        dialog={destDialog}
        title={t("Edit DHCP destination")}
        actions={<Heading text={t("Destinations")} />}
        endpoints={{
          search: `${SETTINGS}search_dest`,
          get: `${SETTINGS}get_dest/`,
          set: `${SETTINGS}set_dest/`,
          add: `${SETTINGS}add_dest/`,
          del: `${SETTINGS}del_dest/`,
        }}
      />
      <ModelGrid
        grid={withStatus(relayGrid, t("Status"))}
        dialog={relayDialog}
        title={t("Edit DHCP relay")}
        actions={<Heading text={t("Relays")} />}
        apply="/api/dhcrelay/service/reconfigure"
        onApplied={() => setApplied((count) => count + 1)}
        reload={applied}
        endpoints={{
          search: `${SETTINGS}search_relay`,
          get: `${SETTINGS}get_relay/`,
          set: `${SETTINGS}set_relay/`,
          add: `${SETTINGS}add_relay/`,
          del: `${SETTINGS}del_relay/`,
          toggle: `${SETTINGS}toggle_relay/`,
        }}
      />
    </Stack>
  );
}
