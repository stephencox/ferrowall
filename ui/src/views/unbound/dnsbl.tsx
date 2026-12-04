// views/OPNsense/Unbound/dnsbl.volt: Services: Unbound DNS: Blocklist. Two tabs, the URL's
// hash picking one (each pick put in the history): Blocklists, the policies' grid over the
// dnsbl form, and Tester, which asks `diagnostics/testBlocklist` about a domain and source
// and shows its answer as JSON. Apply (`service/dnsbl`) is left off the Tester tab.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import Tabs from "@mui/material/Tabs";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import { useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { SETTINGS, UnboundService } from "./shared";

const TABS = ["blocklists", "blocklist_tester"] as const;
type Kind = (typeof TABS)[number];

const tabOf = (hash: string): Kind =>
  (TABS as readonly string[]).includes(hash) ? (hash as Kind) : "blocklists";

/** The Tester tab: a domain and a source, and what the blocklist answers for them. */
function Tester() {
  const t = useTranslations();
  const [domain, setDomain] = useState("");
  const [src, setSrc] = useState("");
  const [busy, setBusy] = useState(false);
  const [answer, setAnswer] = useState<Record<string, unknown> | null>();
  const [failure, setFailure] = useState<string>();
  const test = async () => {
    setBusy(true);
    setFailure(undefined);
    try {
      setAnswer(
        await call<Record<string, unknown> | null>(
          "POST",
          "/api/unbound/diagnostics/testBlocklist",
          { domain, src },
        ),
      );
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    } finally {
      setBusy(false);
    }
  };
  const shown =
    answer && (answer.status !== undefined || answer.action !== undefined);
  return (
    <Stack spacing={2}>
      <Table size="small">
        <TableHead>
          <TableRow>
            <TableCell>{t("Property")}</TableCell>
            <TableCell>{t("Value")}</TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          <TableRow>
            <TableCell>{t("Domain")}</TableCell>
            <TableCell>
              <TextField
                size="small"
                value={domain}
                slotProps={{ htmlInput: { "aria-label": t("Domain") } }}
                onChange={(event) => setDomain(event.target.value)}
              />
            </TableCell>
          </TableRow>
          <TableRow>
            <TableCell>{t("Source")}</TableCell>
            <TableCell>
              <TextField
                size="small"
                value={src}
                slotProps={{ htmlInput: { "aria-label": t("Source") } }}
                onChange={(event) => setSrc(event.target.value)}
              />
            </TableCell>
          </TableRow>
          <TableRow>
            <TableCell />
            <TableCell>
              <Button
                variant="contained"
                disabled={busy}
                onClick={() => void test()}
                endIcon={busy ? <CircularProgress size={16} /> : null}
              >
                {t("Test")}
              </Button>
            </TableCell>
          </TableRow>
        </TableBody>
      </Table>
      {failure && <Alert severity="error">{failure}</Alert>}
      {answer !== undefined && (
        <Box>
          <Typography>{t("Result")}</Typography>
          {shown ? (
            <Box
              component="pre"
              sx={{ whiteSpace: "pre-wrap", wordBreak: "keep-all" }}
            >
              {JSON.stringify(answer, null, 2)}
            </Box>
          ) : (
            <Typography>-</Typography>
          )}
        </Box>
      )}
    </Stack>
  );
}

export function UnboundDnsbl({ tab = "" }: { tab?: string }) {
  const t = useTranslations();
  const [shown, setShown] = useState<Kind>(() => tabOf(tab));
  const [applied, setApplied] = useState(0);
  const dialog = useForm("OPNsense", "Unbound", "dnsbl");
  const grid = useFormGrid("OPNsense", "Unbound", "dnsbl", "dnsbl");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  return (
    <Stack spacing={2}>
      <UnboundService refresh={applied} />
      <Tabs
        value={shown}
        onChange={(_, next: Kind) => {
          setShown(next);
          window.history.pushState(null, "", `#${next}`);
        }}
      >
        <Tab value="blocklists" label={t("Blocklists")} />
        <Tab value="blocklist_tester" label={t("Tester")} />
      </Tabs>
      <Box hidden={shown !== "blocklists"}>
        <ModelGrid
          grid={grid}
          dialog={dialog}
          title={t("Edit Blocklist")}
          apply="/api/unbound/service/dnsbl"
          onApplied={() => setApplied((count) => count + 1)}
          endpoints={{
            search: `${SETTINGS}searchDnsbl/`,
            get: `${SETTINGS}getDnsbl/`,
            set: `${SETTINGS}setDnsbl/`,
            add: `${SETTINGS}addDnsbl/`,
            del: `${SETTINGS}delDnsbl/`,
            toggle: `${SETTINGS}toggleDnsbl/`,
          }}
        />
      </Box>
      <Box hidden={shown !== "blocklist_tester"}>
        <Tester />
      </Box>
    </Stack>
  );
}
