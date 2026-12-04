// views/OPNsense/Unbound/dot.volt, for Services: Unbound DNS: Query Forwarding
// (`/ui/unbound/forward`) and DNS over TLS (`/ui/unbound/dot`): "Use System Nameservers"
// (the forwarding form, saved as soon as it is clicked; while on, the name servers in use
// from `settings/get_nameservers`), the "Custom forwarding" grid over dialogDot through the
// page's own actions (`*Forward` or `*Dot`), and Apply (`service/reconfigure`). A forward
// has no Verify CN; a DoT server no TCP upstream.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { useEffect, useRef, useState } from "react";
import { call } from "../../api";
import type { FieldRenderer, Shown } from "../../forms/FormBody";
import { useModelForm } from "../../forms/ModelForm";
import type { FormDefinition } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { SETTINGS, UnboundService } from "./shared";

export type Kind = "Forward" | "Dot";

/** The name servers `toggleNameservers(true)` shows, or why there are none. */
function Nameservers() {
  const t = useTranslations();
  const [servers, setServers] = useState<unknown>();
  useEffect(() => {
    call<unknown>("GET", `${SETTINGS}get_nameservers`).then(setServers, () =>
      setServers([]),
    );
  }, []);
  if (servers === undefined) return null;
  const list = Array.isArray(servers) ? servers.map(String) : [];
  if (list.length > 0 && !list.includes(""))
    return (
      <Stack>
        <Typography variant="body2">
          {t("The following nameservers are used:")}
        </Typography>
        <Typography variant="body2" sx={{ fontWeight: "bold" }}>
          {list.join(", ")}
        </Typography>
      </Stack>
    );
  return (
    <Typography variant="body2">
      {t("There are no system nameservers configured. Please do so in ")}
      <Link href="/system_general.php">System: Settings: General</Link>
    </Typography>
  );
}

const on = (value: unknown) => value === true || value === "1";

/** The forwarding switch, saved on each click, and the name servers while it is on. */
function Forwarding({ form }: { form: FormDefinition }) {
  const info: FieldRenderer = ({ model }) =>
    on(model.values["unbound.forwarding.enabled"]) ? <Nameservers /> : null;
  const shown: Shown = (field, values) =>
    !("id" in field) ||
    field.id !== "unbound.forwarding.info" ||
    on(values["unbound.forwarding.enabled"]);
  const settings = useModelForm(
    form,
    `${SETTINGS}get`,
    `${SETTINGS}set`,
    shown,
    { "unbound.forwarding.info": info },
  );
  const save = useRef(settings.save);
  useEffect(() => {
    save.current = settings.save;
  });
  const { changes } = settings;
  useEffect(() => {
    if (changes > 0) void save.current();
  }, [changes]);
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack spacing={3}>{settings.body}</Stack>
    </Paper>
  );
}

export function UnboundDot({ kind }: { kind: Kind }) {
  const t = useTranslations();
  const form = useForm("OPNsense", "Unbound", "forwarding");
  const dialog = useForm("OPNsense", "Unbound", "dialogDot");
  const grid = useFormGrid("OPNsense", "Unbound", "dialogDot", "dialogDot");
  const [applied, setApplied] = useState(0);
  const failed = [form, dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (
    !form ||
    !dialog ||
    !grid ||
    form instanceof Error ||
    dialog instanceof Error ||
    grid instanceof Error
  )
    return <LinearProgress />;
  const hidden = kind === "Forward" ? "dot.verify" : "dot.forward_tcp_upstream";
  const byKind: Shown = (field) => !("id" in field) || field.id !== hidden;
  return (
    <Stack spacing={2}>
      <UnboundService refresh={applied} />
      <Forwarding form={form} />
      <ModelGrid
        grid={grid}
        dialog={dialog}
        title={t("Edit server")}
        shown={byKind}
        apply="/api/unbound/service/reconfigure"
        onApplied={() => setApplied((count) => count + 1)}
        actions={
          <Typography sx={{ fontWeight: 800, fontStyle: "italic" }}>
            {t("Custom forwarding")}
          </Typography>
        }
        endpoints={{
          search: `${SETTINGS}search${kind}/`,
          get: `${SETTINGS}get${kind}/`,
          set: `${SETTINGS}set${kind}/`,
          add: `${SETTINGS}add${kind}/`,
          del: `${SETTINGS}del${kind}/`,
          toggle: `${SETTINGS}toggle${kind}/`,
        }}
      />
      <Typography variant="body2">
        {t(
          'Please note that entries without a specific domain (and thus all domains) specified in both Query Forwarding and DNS over TLS\n        are considered duplicates, DNS over TLS will be preferred. If "Use System Nameservers" is checked, Unbound will use the DNS servers entered\n        in System->Settings->General or those obtained via DHCP or PPP on WAN if the "Allow DNS server list to be overridden by DHCP/PPP on WAN" is checked.',
        )}
      </Typography>
    </Stack>
  );
}

export function UnboundForward() {
  return <UnboundDot kind="Forward" />;
}

export function UnboundDnsOverTls() {
  return <UnboundDot kind="Dot" />;
}
