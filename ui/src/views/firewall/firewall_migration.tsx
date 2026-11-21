// views/OPNsense/Firewall/firewall_migration.volt: Firewall: Migration assistant. A tab for
// each kind of legacy rule there still is (the filter rules, the outbound NAT rules, by
// `migration/count_*`; the filter rules' first), each with its steps: the backups, the export
// (`migration/download_*`, with the count), the import on the new page, and the removal of
// every legacy rule of that kind (asked first), which goes on to the new page.
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Chip from "@mui/material/Chip";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import Link from "@mui/material/Link";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useEffect, useState, type ReactNode } from "react";
import { call } from "../../api";
import { useTranslations } from "../../i18n";

const API = "/api/firewall/migration/";

type Kind = "rules" | "outbound";

const RULES_TEXT =
  "\n    To switch from the legacy rules to the new rules interface, a migration is needed.\n    As this can be a risky operation, manual intervention is required.\n\n    This module assists you in moving your rules to the new application and offers pointers to\n    various components available to guide you through the process.\n\n    When using a ZFS based setup, you can use snapshots to revert back to the old situation when accidents happen.\n    The other option is to use configuration history to undo changes or backup your configuration [1].\n\n    To prevent being locked out during the process, do not disable the anti-lockout rule and access the machine\n    via your LAN interface [2].\n\n    With all preparations in place, we can export the rules into a format our new rules interface understands [3].\n\n    {tip} Use a tool like Microsoft Excel to inspect and modify rules in the CSV file before importing them or when certain validations fail.\n\n    Now we can import the existing rules into the new user interface [4].\n\n    After validating the rules are as expected, you can remove all legacy rules via [5] which forwards you to the new rules page after completion.\n\n";

const OUTBOUND_TEXT =
  "\n    To switch from the legacy outbound NAT rules to the new Source NAT rules interface, a migration is needed.\n    As this can be a risky operation, manual intervention is required.\n\n    This module assists you in exporting legacy outbound NAT rules into a format the new Source NAT rules interface understands.\n\n    When using a ZFS based setup, you can use snapshots to revert back to the old situation when accidents happen.\n    The other option is to use configuration history to undo changes or backup your configuration [1].\n\n    With all preparations in place, you can export the legacy outbound NAT rules [2].\n\n    {tip} Use a tool like Microsoft Excel to inspect and modify rules in the CSV file before importing them or when certain validations fail.\n\n    Now you can import the exported rules into the new Source NAT user interface [3].\n\n    After validating the imported rules, review the configured Source NAT mode in the new interface and apply the firewall configuration.\n\n";

/** One numbered step, as the stock list numbers them. */
function Step({ number, children }: { number: number; children: ReactNode }) {
  return (
    <Stack direction="row" spacing={1.5} sx={{ alignItems: "center", my: 1 }}>
      <Box
        sx={{
          width: 30,
          height: 30,
          borderRadius: "50%",
          bgcolor: "#d7385e",
          color: "#fff",
          display: "inline-flex",
          alignItems: "center",
          justifyContent: "center",
          fontSize: 14,
          flex: "none",
        }}
      >
        {number}
      </Box>
      <span>{children}</span>
    </Stack>
  );
}

export function FirewallMigration() {
  const t = useTranslations();
  const [counts, setCounts] = useState<Partial<Record<Kind, number>>>({});
  const [tab, setTab] = useState<Kind>();
  const [asking, setAsking] = useState<Kind>();
  const [flushing, setFlushing] = useState(false);

  useEffect(() => {
    const count = (kind: Kind, action: string) =>
      call<{ status?: string; count?: number }>(
        "POST",
        `${API}${action}`,
        {},
      ).then(
        (found) => {
          if (found.status === "ok" && (found.count ?? 0) > 0) {
            setCounts((current) => ({ ...current, [kind]: found.count }));
            // the filter rules' tab is shown first, the outbound one when it is alone
            setTab((current) =>
              kind === "rules" ? "rules" : (current ?? kind),
            );
          }
        },
        () => undefined,
      );
    void count("rules", "count_rules");
    void count("outbound", "count_outbound");
  }, []);

  const flush = (kind: Kind) => {
    setAsking(undefined);
    setFlushing(true);
    call<{ status?: string }>(
      "POST",
      `${API}${kind === "rules" ? "flush" : "flush_outbound"}`,
      {},
    )
      .then(
        (answer) => {
          if (answer.status === "ok")
            window.location.assign(
              kind === "rules"
                ? "/ui/firewall/filter/"
                : "/ui/firewall/source_nat/",
            );
        },
        () => undefined,
      )
      .finally(() => setFlushing(false));
  };

  const backups = (
    <>
      <Link
        target="_new"
        href="https://docs.opnsense.org/manual/snapshots.html"
      >
        {t("Snapshots")}
      </Link>{" "}
      /{" "}
      <Link
        target="_new"
        href="https://docs.opnsense.org/manual/backups.html#history"
      >
        {t("Configuration history")}
      </Link>
    </>
  );
  const remove = (kind: Kind, label: string) => (
    <>
      <Link component="button" type="button" onClick={() => setAsking(kind)}>
        {label}
      </Link>
      {flushing && <CircularProgress size={12} sx={{ ml: 1 }} />}
    </>
  );
  const count = (kind: Kind) =>
    counts[kind] !== undefined ? (
      <Chip size="small" color="info" label={counts[kind]} sx={{ ml: 1 }} />
    ) : null;

  return (
    <Stack spacing={2}>
      {tab !== undefined && (
        <Tabs value={tab} onChange={(_, value: Kind) => setTab(value)}>
          {counts.rules !== undefined && (
            <Tab value="rules" label={t("Firewall rules")} />
          )}
          {counts.outbound !== undefined && (
            <Tab value="outbound" label={t("Outbound NAT rules")} />
          )}
        </Tabs>
      )}
      {tab === "rules" && (
        <Paper sx={{ p: 2 }}>
          <Box
            component="pre"
            sx={{ whiteSpace: "pre-wrap", fontFamily: "inherit" }}
          >
            {t(RULES_TEXT)}
          </Box>
          <Step number={1}>{backups}</Step>
          <Step number={2}>
            <Link target="_new" href="/system_advanced_firewall.php">
              {t("Do not disable anti-lockout in advanced settings")}
            </Link>
          </Step>
          <Step number={3}>
            <Link href={`${API}download_rules`}>
              {t("Export current rules")}
            </Link>
            {count("rules")}
          </Step>
          <Step number={4}>
            <Link target="_new" href="/ui/firewall/filter/">
              {t("Import rules using the button in the grid footer")}
            </Link>
          </Step>
          <Step number={5}>
            {remove("rules", t("Remove all legacy firewall rules"))}
          </Step>
        </Paper>
      )}
      {tab === "outbound" && (
        <Paper sx={{ p: 2 }}>
          <Box
            component="pre"
            sx={{ whiteSpace: "pre-wrap", fontFamily: "inherit" }}
          >
            {t(OUTBOUND_TEXT)}
          </Box>
          <Step number={1}>{backups}</Step>
          <Step number={2}>
            <Link href={`${API}download_outbound`}>
              {t("Export legacy outbound NAT rules")}
            </Link>
            {count("outbound")}
          </Step>
          <Step number={3}>
            <Link target="_new" href="/ui/firewall/source_nat/">
              {t("Import rules using the button in the grid footer")}
            </Link>
          </Step>
          <Step number={4}>
            {remove("outbound", t("Remove all legacy outbound NAT rules"))}
          </Step>
        </Paper>
      )}
      <Dialog open={asking !== undefined} onClose={() => setAsking(undefined)}>
        <DialogTitle>{t("Flush")}</DialogTitle>
        <DialogContent>
          {asking === "rules"
            ? t("Are you sure you want to remove all legacy firewall rules.")
            : t(
                "Are you sure you want to remove all legacy outbound NAT rules.",
              )}
        </DialogContent>
        <DialogActions>
          <Button color="warning" onClick={() => asking && flush(asking)}>
            {t("Yes")}
          </Button>
          <Button onClick={() => setAsking(undefined)}>{t("No")}</Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
