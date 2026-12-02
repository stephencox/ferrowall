// general.volt's Instances tab: the instances grid over dialogEditWireguardServer, its
// public key with the gear that fills both keys from `server/key_pair`.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { generated } from "./keys";

const API = "/api/wireguard/server/";
const FORM = "dialogEditWireguardServer";

const pubkey = generated("Generate new keypair.", `${API}key_pair`, [
  ["server.pubkey", "pubkey"],
  ["server.privkey", "privkey"],
]);

export function Instances({ reload }: { reload: number }) {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Wireguard", FORM);
  const grid = useFormGrid("OPNsense", "Wireguard", FORM, FORM);
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  return (
    <ModelGrid
      grid={grid}
      dialog={dialog}
      title={t("Edit instance")}
      reload={reload}
      renderers={{ "server.pubkey": pubkey }}
      endpoints={{
        search: `${API}search_server`,
        get: `${API}get_server/`,
        set: `${API}set_server/`,
        add: `${API}add_server/`,
        del: `${API}del_server/`,
        toggle: `${API}toggle_server/`,
      }}
    />
  );
}
