// views/OPNsense/Diagnostics/netflow.volt: Reporting: NetFlow. Capture is the
// `netflow_capture` form over `diagnostics/netflow/getconfig` (Apply saves through
// `setconfig`, then `reconfigure`), with Reset Netflow Data beside it; Cache lists the
// capture's netgraph nodes (`cache_stats`) by name, asked when the tab opens and on Refresh.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import Tabs from "@mui/material/Tabs";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { ModelForm } from "../../forms/ModelForm";
import { useForm } from "../../forms/useForm";
import { useTranslations } from "../../i18n";

const API = "/api/diagnostics/netflow/";

/** `cache_stats`: each netgraph node's counts (flowctl_stats.py), or `[]`. */
type CacheStats = Record<string, Record<string, string | number | undefined>>;

/** The Cache table's columns after the node's name, as the volt fills them. */
const FIELDS = ["if", "DstIPaddresses", "SrcIPaddresses", "Pkts"];

export function DiagnosticsNetflow() {
  const t = useTranslations();
  const form = useForm("OPNsense", "Diagnostics", "netflow_capture");
  const [tab, setTab] = useState<"capture" | "cache">("capture");
  const [stats, setStats] = useState<CacheStats>({});
  const [resetting, setResetting] = useState(false);
  const [failure, setFailure] = useState<string>();
  const titleId = useId();
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  const refresh = useCallback(() => {
    call<CacheStats | never[]>("GET", `${API}cache_stats`).then(
      (answer) => {
        if (alive.current) setStats(Array.isArray(answer) ? {} : answer);
      },
      () => undefined,
    );
  }, []);
  const reset = async () => {
    setResetting(false);
    try {
      await call<unknown>("POST", `${API}reset`, {});
    } catch (thrown: unknown) {
      if (alive.current) setFailure(describe(thrown));
    }
  };
  if (form instanceof Error)
    return <Alert severity="error">{form.message}</Alert>;
  if (!form) return <LinearProgress />;
  return (
    <Stack spacing={2}>
      <Tabs
        value={tab}
        onChange={(_, next: typeof tab) => {
          setTab(next);
          if (next === "cache") refresh();
        }}
      >
        <Tab value="capture" label={t("Capture")} />
        <Tab value="cache" label={t("Cache")} />
      </Tabs>
      {failure && <Alert severity="error">{failure}</Alert>}
      <Box hidden={tab !== "capture"}>
        <Stack spacing={2}>
          <ModelForm
            form={form}
            get={`${API}getconfig`}
            set={`${API}setconfig`}
            apply={`${API}reconfigure`}
          />
          <Box>
            <Button variant="outlined" onClick={() => setResetting(true)}>
              {t("Reset Netflow Data")}
            </Button>
          </Box>
        </Stack>
      </Box>
      {tab === "cache" && (
        <Paper variant="outlined" sx={{ p: 2 }}>
          <Stack spacing={2}>
            <Table size="small">
              <TableHead>
                <TableRow>
                  <TableCell>{t("Flow")}</TableCell>
                  <TableCell>{t("Interface")}</TableCell>
                  <TableCell>{t("Destinations")}</TableCell>
                  <TableCell>{t("Sources")}</TableCell>
                  <TableCell>{t("Pkts")}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {Object.keys(stats)
                  .sort()
                  .map((node) => (
                    <TableRow key={node}>
                      <TableCell>{node}</TableCell>
                      {FIELDS.map((field) => (
                        <TableCell key={field}>
                          {String(stats[node]?.[field] ?? "")}
                        </TableCell>
                      ))}
                    </TableRow>
                  ))}
              </TableBody>
            </Table>
            <Box>
              <Button variant="contained" onClick={refresh}>
                {t("Refresh")}
              </Button>
            </Box>
          </Stack>
        </Paper>
      )}
      <Dialog
        open={resetting}
        onClose={() => setResetting(false)}
        aria-labelledby={titleId}
      >
        <DialogTitle id={titleId}>{t("Remove")}</DialogTitle>
        <DialogContent>
          {t(
            "Do you really want to reset the netflow data? This will erase all Insight graph data.",
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setResetting(false)}>{t("Cancel")}</Button>
          <Button color="error" onClick={() => void reset()}>
            {t("Yes")}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
