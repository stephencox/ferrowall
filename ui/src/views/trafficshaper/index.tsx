// views/OPNsense/TrafficShaper/index.volt: Firewall: Shaper: Settings. The pipes, queues
// and rules, a tab each (the page's hash picks one, each pick put in the history), each a
// grid over its dialog form with its row toggle, all three loaded at once as the stock page
// loads them; pipes and queues import and export CSV.
// Apply is `trafficshaper/service/reconfigure`; Reset, once asked, flushes and reloads
// (`service/flushreload`).
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useEffect, useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { useForm, useFormGrid } from "../../forms/useForm";
import { CsvImportDialog } from "../../grid/CsvImportDialog";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/trafficshaper/";

const TABS = ["pipes", "queues", "rules"] as const;
type Kind = (typeof TABS)[number];

/** Each tab's form, dialog title and actions' names. */
const KINDS: Record<
  Kind,
  { form: string; title: string; one: string; csv: boolean }
> = {
  pipes: { form: "dialogPipe", title: "Edit pipe", one: "pipe", csv: true },
  queues: { form: "dialogQueue", title: "Edit queue", one: "queue", csv: true },
  rules: { form: "dialogRule", title: "Edit rule", one: "rule", csv: false },
};

/** One tab's grid, its form's dialog, and its CSV commands. */
function Grid({ kind }: { kind: Kind }) {
  const t = useTranslations();
  const { form, title, one, csv } = KINDS[kind];
  const dialog = useForm("OPNsense", "TrafficShaper", form);
  const grid = useFormGrid("OPNsense", "TrafficShaper", form, form);
  const [importing, setImporting] = useState(false);
  const [reload, setReload] = useState(0);
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  const settings = `${API}settings/`;
  return (
    <>
      <ModelGrid
        grid={grid}
        dialog={dialog}
        title={t(title)}
        reload={reload}
        actions={
          csv && (
            <>
              <Button size="small" onClick={() => setImporting(true)}>
                {t("Import csv")}
              </Button>
              <Button
                size="small"
                component="a"
                href={`${settings}download_${kind}`}
                target="_blank"
              >
                {t("Export as csv")}
              </Button>
            </>
          )
        }
        endpoints={{
          search: `${settings}search_${kind}`,
          get: `${settings}get_${one}/`,
          set: `${settings}set_${one}/`,
          add: `${settings}add_${one}/`,
          del: `${settings}del_${one}/`,
          toggle: `${settings}toggle_${one}/`,
        }}
      />
      {csv && (
        <CsvImportDialog
          open={importing}
          title={t("Import csv")}
          endpoint={`${settings}upload_${kind}`}
          onClose={() => setImporting(false)}
          onDone={() => setReload((count) => count + 1)}
        />
      )}
    </>
  );
}

export function TrafficShaper() {
  const t = useTranslations();
  const fromHash = (): Kind => {
    const hash = window.location.hash.slice(1);
    return (TABS as readonly string[]).includes(hash)
      ? (hash as Kind)
      : "pipes";
  };
  const [tab, setTab] = useState<Kind>(fromHash);
  const [applying, setApplying] = useState(false);
  const [flushing, setFlushing] = useState(false);
  const [asking, setAsking] = useState(false);
  const [failure, setFailure] = useState<string>();
  useEffect(() => {
    const changed = () => setTab(fromHash());
    window.addEventListener("hashchange", changed);
    return () => window.removeEventListener("hashchange", changed);
  });
  const post = (action: string, busy: (on: boolean) => void) => {
    busy(true);
    call<{ status?: string }>("POST", `${API}service/${action}`, {})
      .then(
        () => undefined,
        (error: unknown) => setFailure(describe(error)),
      )
      .finally(() => busy(false));
  };
  return (
    <Stack spacing={2}>
      <Tabs
        value={tab}
        onChange={(_, value: Kind) => {
          setTab(value);
          window.history.pushState(null, "", `#${value}`);
        }}
      >
        <Tab value="pipes" label={t("Pipes")} />
        <Tab value="queues" label={t("Queues")} />
        <Tab value="rules" label={t("Rules")} />
      </Tabs>
      {/* Every tab's grid loads, as the stock page loads them; the one picked shows. */}
      {TABS.map((kind) => (
        <Box key={kind} hidden={kind !== tab}>
          <Grid kind={kind} />
        </Box>
      ))}
      {failure && <Alert severity="error">{failure}</Alert>}
      <Stack direction="row" spacing={1}>
        <Button
          variant="contained"
          disabled={applying}
          onClick={() => post("reconfigure", setApplying)}
          endIcon={applying ? <CircularProgress size={16} /> : null}
        >
          {t("Apply")}
        </Button>
        <Button
          variant="contained"
          disabled={flushing}
          onClick={() => setAsking(true)}
          endIcon={flushing ? <CircularProgress size={16} /> : null}
        >
          {t("Reset")}
        </Button>
      </Stack>
      <Dialog
        open={asking}
        onClose={() => setAsking(false)}
        aria-labelledby="flush-title"
      >
        <DialogTitle id="flush-title">{t("Flush")}</DialogTitle>
        <DialogContent>
          {t(
            "Are you sure you want to flush and reload all? this might have impact on other services using the same technology underneath (such as Captive portal)",
          )}
        </DialogContent>
        <DialogActions>
          <Button
            color="warning"
            onClick={() => {
              setAsking(false);
              post("flushreload", setFlushing);
            }}
          >
            {t("Yes")}
          </Button>
          <Button onClick={() => setAsking(false)}>{t("No")}</Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
