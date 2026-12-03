// views/OPNsense/Wireguard/general.volt: VPN: WireGuard. Three tabs, the URL's hash picking
// one (each pick put in the history, a hash change followed): Instances, Peers and the Peer
// generator, each grid searched again when its tab is shown. Under them WireGuard's switch
// (`general/get`), and Apply (base_apply_button.volt), which saves the switch first and
// reconfigures (`service/reconfigure`) only once that worked.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { useModelForm } from "../../forms/ModelForm";
import type { FormDefinition } from "../../forms/types";
import { useForm } from "../../forms/useForm";
import { useTranslations } from "../../i18n";
import { Instances } from "./instances";
import { PeerGenerator, type Reference } from "./peer_generator";
import { Peers } from "./peers";

const API = "/api/wireguard/";
const TABS = ["instances", "peers", "configbuilder"] as const;
type Kind = (typeof TABS)[number];

const tabOf = (hash: string): Kind =>
  (TABS as readonly string[]).includes(hash) ? (hash as Kind) : "instances";

/** WireGuard's switch and Apply; the switch hidden on the generator tab, Apply too while
 * it shows a stored peer (26.7.10). */
function Switch({
  form,
  formHidden,
  applyHidden,
}: {
  form: FormDefinition;
  formHidden: boolean;
  applyHidden: boolean;
}) {
  const t = useTranslations();
  const general = useModelForm(form, `${API}general/get`, `${API}general/set`);
  const [applying, setApplying] = useState(false);
  const [failure, setFailure] = useState<string>();
  const apply = async () => {
    setApplying(true);
    setFailure(undefined);
    try {
      if (!(await general.save())) return;
      await call<unknown>("POST", `${API}service/reconfigure`, {});
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    } finally {
      setApplying(false);
    }
  };
  return (
    <>
      <Paper variant="outlined" sx={{ p: 2 }} hidden={formHidden}>
        <Stack spacing={3}>{general.body}</Stack>
      </Paper>
      <Stack spacing={1} hidden={applyHidden}>
        {failure && (
          <Alert severity="warning" title={t("Error reconfiguring service.")}>
            {failure}
          </Alert>
        )}
        <Box>
          <Button
            variant="contained"
            disabled={applying || general.busy}
            onClick={() => void apply()}
            endIcon={applying ? <CircularProgress size={16} /> : null}
          >
            {t("Apply")}
          </Button>
        </Box>
      </Stack>
    </>
  );
}

export function WireguardGeneral({ tab }: { tab: string }) {
  const t = useTranslations();
  const [shown, setShown] = useState<Kind>(() => tabOf(tab));
  const [hash, setHash] = useState(tab);
  // Opening on the generator shows it, as the volt's click on its tab does.
  const [reloads, setReloads] = useState<Record<Kind, number>>(() => ({
    instances: 0,
    peers: 0,
    configbuilder: tabOf(tab) === "configbuilder" ? 1 : 0,
  }));
  const general = useForm("OPNsense", "Wireguard", "general");
  // A stored peer opened from the Peers grid, for the generator to show.
  const [reference, setReference] = useState<Reference | null>(null);
  const show = (next: Kind, opened: Reference | null = null) => {
    setShown(next);
    setReference(opened);
    setReloads((counts) => ({ ...counts, [next]: counts[next] + 1 }));
  };
  // A new hash (a menu entry of this page) shows its tab, as the volt's hashchange
  // handler does; a click has already shown its own.
  if (tab !== hash) {
    setHash(tab);
    if (tabOf(tab) !== shown) show(tabOf(tab));
  }
  return (
    <Stack spacing={2}>
      <Tabs
        value={shown}
        onChange={(_, next: Kind) => {
          show(next);
          window.history.pushState(null, "", `#${next}`);
        }}
      >
        <Tab value="instances" label={t("Instances")} />
        <Tab value="peers" label={t("Peers")} />
        <Tab value="configbuilder" label={t("Peer generator")} />
      </Tabs>
      <Box hidden={shown !== "peers"}>
        <Peers
          reload={reloads.peers}
          onOpen={(row) => {
            show("configbuilder", row);
            window.history.pushState(null, "", "#configbuilder");
          }}
        />
      </Box>
      <Box hidden={shown !== "instances"}>
        <Instances reload={reloads.instances} />
      </Box>
      <Box hidden={shown !== "configbuilder"}>
        <PeerGenerator
          shown={reloads.configbuilder}
          reference={reference}
          onCancel={() => {
            show("peers");
            window.history.pushState(null, "", "#peers");
          }}
        />
      </Box>
      {general instanceof Error ? (
        <Alert severity="error">{general.message}</Alert>
      ) : !general ? (
        <LinearProgress />
      ) : (
        <Switch
          form={general}
          formHidden={shown === "configbuilder"}
          applyHidden={shown === "configbuilder" && reference !== null}
        />
      )}
    </Stack>
  );
}
