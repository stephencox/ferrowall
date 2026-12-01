// views/OPNsense/IPsec/settings.volt: VPN: IPsec: Mobile & Advanced Settings. The settings
// form's tabs (`ipsec/settings/get`), and after them the swanctl.conf tab: its Download
// asks once, as the stock page does, whether to fetch a file that may hold secrets, then
// saves `connections/swanctl`'s content as `swanctl.conf_<timestamp>.txt`. Apply saves the
// form, then `ipsec/service/reconfigure`; it is hidden on the swanctl.conf tab.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import { useState, type ReactNode } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { useModelForm } from "../../forms/ModelForm";
import type { FormDefinition } from "../../forms/types";
import { useForm } from "../../forms/useForm";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";
import { download } from "../trust/shared";

interface Swanctl {
  status?: string;
  content?: string;
  message?: string;
}

/** `new Date().toISOString()` as the stock page cuts it: `YYYYMMDD-HHMMSS`. */
function stamp(now: Date) {
  return now.toISOString().replace(/[-:]/g, "").replace("T", "-").split(".")[0];
}

/** The swanctl.conf tab: Download, after the stock page's warning the first time. */
function SwanctlDownload() {
  const t = useTranslations();
  const [asking, setAsking] = useState(false);
  const [acknowledged, setAcknowledged] = useState(false);
  const [failure, setFailure] = useState<string>();
  const fetchAndDownload = async () => {
    setFailure(undefined);
    try {
      const answer = await call<Swanctl>(
        "GET",
        "/api/ipsec/connections/swanctl",
      );
      if (answer.status === "success")
        download(answer.content ?? "", `swanctl.conf_${stamp(new Date())}.txt`);
      else
        setFailure(
          answer.message ?? t("Failed to download the configuration file."),
        );
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    }
  };
  return (
    <Stack spacing={2} sx={{ py: 2 }}>
      <Box>
        <Button
          variant="contained"
          onClick={() =>
            acknowledged ? void fetchAndDownload() : setAsking(true)
          }
        >
          {t("Download")}
        </Button>
      </Box>
      {failure && (
        <Alert severity="warning">
          {t("Download Error")}: {failure}
        </Alert>
      )}
      <Dialog open={asking} onClose={() => setAsking(false)}>
        <DialogTitle>{t("Warning")}</DialogTitle>
        <DialogContent>
          {t(
            "The file you are about to download may contain sensitive data. Please handle it with care.",
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAsking(false)}>{t("Cancel")}</Button>
          <Button
            variant="contained"
            onClick={() => {
              setAsking(false);
              setAcknowledged(true);
              void fetchAndDownload();
            }}
          >
            {t("Download")}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}

function Settings({ form }: { form: FormDefinition }) {
  const t = useTranslations();
  const [extra] = useState<[string, ReactNode][]>(() => [
    [t("swanctl.conf"), <SwanctlDownload key="swanctl" />],
  ]);
  const settings = useModelForm(
    form,
    "/api/ipsec/settings/get",
    "/api/ipsec/settings/set",
    undefined,
    undefined,
    extra,
  );
  const [applying, setApplying] = useState(false);
  const [failure, setFailure] = useState<string>();
  const formTabs = form.tabs?.length ?? 0;
  const apply = async () => {
    setApplying(true);
    setFailure(undefined);
    try {
      if (!(await settings.save())) return;
      await call<unknown>("POST", "/api/ipsec/service/reconfigure", {});
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    } finally {
      setApplying(false);
    }
  };
  return (
    <>
      <Paper variant="outlined" sx={{ p: 2 }}>
        <Stack spacing={3}>{settings.body}</Stack>
      </Paper>
      {settings.tab < formTabs && (
        <Stack spacing={1}>
          {failure && <Alert severity="error">{failure}</Alert>}
          <Box>
            <Button
              variant="contained"
              disabled={applying || settings.busy}
              onClick={() => void apply()}
              endIcon={applying ? <CircularProgress size={16} /> : undefined}
            >
              {t("Apply")}
            </Button>
          </Box>
        </Stack>
      )}
    </>
  );
}

export function IpsecSettings() {
  const form = useForm("OPNsense", "IPsec", "settings");
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="ipsec" />
      </Stack>
      {form instanceof Error ? (
        <Alert severity="error">{form.message}</Alert>
      ) : !form ? (
        <LinearProgress />
      ) : (
        <Settings form={form} />
      )}
    </Stack>
  );
}
