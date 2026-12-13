// www/system_advanced_firewall.php: Firewall: Settings: Advanced, over /ferrowall/www/. The
// page's sections and rows as the stock form has them, each box posting the stock form's
// value, the syncookie values shown for adaptive only (and posted always, as the stock
// form's hidden fields are), the default sizes from the system's memory, and the setting the
// address names (`#<setting>`) scrolled to and pointed at, as window_highlight_table_option()
// does.
import ArrowForwardIcon from "@mui/icons-material/ArrowForward";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import FormControlLabel from "@mui/material/FormControlLabel";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import { useEffect, useState, type ReactNode } from "react";
import { call } from "../api";
import { ActionBar } from "../forms/ActionBar";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { FailedSteps } from "./FailedSteps";
import { InputErrors } from "./InputErrors";
import { Select, text, ticked, type Form } from "./interfaces/common";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_HEAD,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
  WRAP_HELP,
} from "../table/stack";

const PAGE = "/ferrowall/www/system_advanced_firewall.php";

interface PageData {
  pconfig: Form;
  default_state_size: number;
  default_table_entries: number;
  lockout_interface: string;
}

interface Answer {
  result: string;
  savemsg?: string;
  input_errors?: string[];
  failed_steps?: string[];
}

/** The value each box posts, as the stock form's `value` (`on` where it has none). */
const BOXES: Record<string, string> = {
  natreflection: "yes",
  enablebinatreflection: "yes",
  enablenatreflectionhelper: "yes",
  skip_rules_gw_down: "yes",
  lb_use_sticky: "yes",
  pf_share_forward: "yes",
  pf_disable_force_gw: "yes",
  schedule_states: "yes",
  logdefaultblock: "yes",
  logdefaultpass: "yes",
  logoutboundnat: "yes",
  logbogons: "yes",
  logprivatenets: "yes",
  keepcounters: "on",
  "state-policy": "on",
  disablefilter: "yes",
  bypassstaticroutes: "yes",
  disablereplyto: "yes",
  noantilockout: "yes",
  no_ipv6_rfc4890_req: "1",
  no_port0_block: "1",
  no_sshlockout: "1",
  no_virusprot: "1",
  checkaliasesurlcert: "yes",
};

/** The text fields and selects, in the stock form's order (they post what they hold). */
const FIELDS = [
  "bogonsinterval",
  "srctrack",
  "pfdebug",
  "optimization",
  "adaptivestart",
  "adaptiveend",
  "maximumstates",
  "maximumfrags",
  "maximumtableentries",
  "aliasesresolveinterval",
  "syncookies",
  "syncookies_adaptstart",
  "syncookies_adaptend",
];

/** The fields in the stock form's order, to post them so. */
const ORDER = [
  "natreflection",
  "enablebinatreflection",
  "enablenatreflectionhelper",
  "bogonsinterval",
  "skip_rules_gw_down",
  "lb_use_sticky",
  "srctrack",
  "pf_share_forward",
  "pf_disable_force_gw",
  "schedule_states",
  "logdefaultblock",
  "logdefaultpass",
  "logoutboundnat",
  "logbogons",
  "logprivatenets",
  "keepcounters",
  "pfdebug",
  "optimization",
  "state-policy",
  "disablefilter",
  "adaptivestart",
  "adaptiveend",
  "maximumstates",
  "maximumfrags",
  "maximumtableentries",
  "bypassstaticroutes",
  "disablereplyto",
  "noantilockout",
  "no_ipv6_rfc4890_req",
  "no_port0_block",
  "no_sshlockout",
  "no_virusprot",
  "aliasesresolveinterval",
  "checkaliasesurlcert",
  "syncookies",
  "syncookies_adaptstart",
  "syncookies_adaptend",
];

/** The form as the stock page posts it: each ticked box's value, every field's text. */
export function advancedPosted(form: Form): Record<string, string> {
  const body: Record<string, string> = {};
  for (const name of ORDER) {
    const box = BOXES[name];
    if (box !== undefined) {
      if (ticked(form[name])) body[name] = box;
    } else if (FIELDS.includes(name)) body[name] = text(form[name]);
  }
  body.Submit = "Save";
  return body;
}

export function SystemAdvancedFirewall() {
  const t = useTranslations();
  const [data, setData] = useState<PageData>();
  const [form, setForm] = useState<Form>({});
  const [answer, setAnswer] = useState<Answer>();
  const [failure, setFailure] = useState<string>();
  const [busy, setBusy] = useState(false);
  const pointed = window.location.hash.slice(1);

  useEffect(() => {
    call<PageData>("GET", PAGE).then(
      (found) => {
        setData(found);
        // A select shows its first option when it holds none of them.
        setForm({
          ...found.pconfig,
          bogonsinterval: text(found.pconfig.bogonsinterval) || "monthly",
        });
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);
  useEffect(() => {
    if (data && pointed)
      document
        .querySelector(`[data-setting="${CSS.escape(pointed)}"]`)
        ?.scrollIntoView?.({ behavior: "smooth" });
  }, [data, pointed]);

  if (!data)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  const onChange = (key: string, value: unknown) =>
    setForm((current) => ({ ...current, [key]: value }));
  const save = async () => {
    setBusy(true);
    setFailure(undefined);
    try {
      const found = await call<Answer>("POST", PAGE, advancedPosted(form));
      setAnswer(found);
      window.scrollTo(0, 0);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };

  /** A row: its title (and the stock page's arrow when the address names it), its control. */
  const row = (setting: string, title: string, control: ReactNode) => (
    <TableRow key={setting} data-setting={setting} sx={STACKED_ROW}>
      <TableCell sx={stackedLabel("22%")}>
        {title}
        {pointed === setting && (
          <ArrowForwardIcon
            data-testid="highlighted"
            fontSize="small"
            sx={{ float: "right" }}
          />
        )}
      </TableCell>
      <TableCell sx={STACKED_CELL}>{control}</TableCell>
    </TableRow>
  );
  const box = (name: string, title: string, label = "", help?: ReactNode) =>
    row(
      name,
      title,
      <>
        <FormControlLabel
          control={
            <Checkbox
              checked={ticked(form[name])}
              onChange={(event) => onChange(name, event.target.checked)}
              slotProps={{ input: { "aria-label": label || title } }}
            />
          }
          label={label}
        />
        {help && <Box sx={WRAP_HELP}>{help}</Box>}
      </>,
    );
  const field = (name: string, title: string, help?: ReactNode) =>
    row(
      name,
      title,
      <>
        <TextField
          size="small"
          label={title}
          value={text(form[name])}
          onChange={(event) => onChange(name, event.target.value)}
        />
        {help && <Box sx={WRAP_HELP}>{help}</Box>}
      </>,
    );
  const select = (name: string, title: string, options: [string, string][]) =>
    row(
      name,
      title,
      <Select
        label={title}
        value={text(form[name])}
        options={options}
        onChange={(value) => onChange(name, value)}
      />,
    );
  const section = (title: string, rows: ReactNode[]) => (
    <Paper variant="outlined" key={title}>
      <Table size="small" sx={STACKED_TABLE}>
        <TableHead sx={STACKED_HEAD}>
          <TableRow sx={STACKED_ROW}>
            <TableCell sx={STACKED_CELL} colSpan={2}>
              <strong>{title}</strong>
            </TableCell>
          </TableRow>
        </TableHead>
        <TableBody sx={STACKED_BODY}>{rows}</TableBody>
      </Table>
    </Paper>
  );
  // The stock script's window_highlight_table_option() throws when the address names no
  // field (the rule lookup's #search=…), and the rest of the script, which hides the
  // adaptive syncookie values, never runs.
  const named = [...ORDER, "syncookies_adaptstart"].includes(pointed);
  const adaptive =
    text(form.syncookies) === "adaptive" || (pointed !== "" && !named);

  return (
    <Stack spacing={2}>
      {answer?.result === "failed" && answer.input_errors && (
        <InputErrors errors={answer.input_errors} />
      )}
      {answer?.result === "saved" && answer.savemsg && (
        <Alert severity="info">{answer.savemsg}</Alert>
      )}
      <FailedSteps steps={answer?.failed_steps} />
      {failure && <Alert severity="error">{failure}</Alert>}
      {busy && <LinearProgress />}
      {section(t("Network Address Translation"), [
        box("natreflection", t("Reflection for destination NAT")),
        box("enablebinatreflection", t("Reflection for 1:1")),
        box(
          "enablenatreflectionhelper",
          t("Automatic source NAT for Reflection"),
        ),
      ])}
      {section(t("Bogon Networks"), [
        select("bogonsinterval", t("Update Frequency"), [
          ["monthly", t("Monthly")],
          ["weekly", t("Weekly")],
          ["daily", t("Daily")],
        ]),
      ])}
      {section(t("Gateway Monitoring"), [
        box(
          "skip_rules_gw_down",
          t("Skip rules"),
          t("Skip rules when gateway is down"),
        ),
      ])}
      {section(t("Multi-WAN"), [
        box(
          "lb_use_sticky",
          t("Sticky connections"),
          t("Use sticky connections"),
        ),
        field("srctrack", t("Source tracking timeout")),
        box(
          "pf_share_forward",
          t("Shared forwarding"),
          t(
            "Use shared forwarding between packet filter, traffic shaper and captive portal",
          ),
        ),
        box(
          "pf_disable_force_gw",
          t("Disable force gateway"),
          t(
            "Disable automatic rules which force local services to use the assigned interface gateway.",
          ),
        ),
      ])}
      {section(t("Schedules"), [box("schedule_states", t("Schedule States"))])}
      {section(t("Logging"), [
        box(
          "logdefaultblock",
          t("Default block"),
          t("Log packets matched from the default block rules"),
        ),
        box(
          "logdefaultpass",
          t("Default pass"),
          t("Log packets matched from the default pass rules"),
        ),
        box(
          "logoutboundnat",
          t("Source NAT"),
          t("Log packets matched by automatic source NAT rules"),
        ),
        box(
          "logbogons",
          t("Bogon networks"),
          t("Log packets blocked by 'Block Bogon Networks' rules"),
        ),
        box(
          "logprivatenets",
          t("Private networks"),
          t("Log packets blocked by 'Block Private Networks' rules"),
        ),
      ])}
      {section(t("Miscellaneous"), [
        box("keepcounters", t("Keep counters")),
        select("pfdebug", t("Debug"), [
          ["none", t("Do not generate debug messages (none)")],
          [
            "urgent",
            t("Generate debug messages only for serious errors (urgent)"),
          ],
          ["misc", t("Generate debug messages for various errors (misc)")],
          ["loud", t("Generate debug messages for common conditions (loud)")],
        ]),
        select("optimization", t("Firewall Optimization"), [
          ["normal", t("normal")],
          ["high-latency", t("high-latency")],
          ["aggressive", t("aggressive")],
          ["conservative", t("conservative")],
        ]),
        box("state-policy", t("Bind states to interface")),
        box(
          "disablefilter",
          t("Disable Firewall"),
          t("Disable all packet filtering."),
        ),
        row(
          "adaptivestart",
          t("Firewall Adaptive Timeouts"),
          <Box sx={{ display: "flex", gap: 1 }}>
            {(["adaptivestart", "adaptiveend"] as const).map((name, at) => (
              <TextField
                key={name}
                size="small"
                label={at === 0 ? t("start") : t("end")}
                value={text(form[name])}
                onChange={(event) => onChange(name, event.target.value)}
              />
            ))}
          </Box>,
        ),
        field(
          "maximumstates",
          t("Firewall Maximum States"),
          `${t("Note: Leave this blank for the default. On your system the default size is:")} ${String(data.default_state_size)}`,
        ),
        field("maximumfrags", t("Firewall Maximum Fragments")),
        field(
          "maximumtableentries",
          t("Firewall Maximum Table Entries"),
          `${t("On your system the default size is:")} ${String(data.default_table_entries)}`,
        ),
        box(
          "bypassstaticroutes",
          t("Static route filtering"),
          t("Bypass firewall rules for traffic on the same interface"),
        ),
        box(
          "disablereplyto",
          t("Disable reply-to"),
          t("Disable reply-to on WAN rules"),
        ),
        box(
          "noantilockout",
          t("Disable anti-lockout"),
          t("Disable administration anti-lockout rule"),
          t(
            "When this is unchecked, access to the web GUI or SSH on the %s interface is always permitted, regardless of the user-defined firewall rule set. Check this box to disable the automatically added rule, so access is controlled only by the user-defined firewall rules. Ensure you have a firewall rule in place that allows you in, or you will lock yourself out.",
          ).replace("%s", data.lockout_interface),
        ),
        box("no_ipv6_rfc4890_req", t("Disable RFC4890 requirement rules")),
        box("no_port0_block", t("Disable port 0 block")),
        box("no_sshlockout", t("Disable sshlockout")),
        box("no_virusprot", t("Disable rate limit rule")),
        field("aliasesresolveinterval", t("Aliases Resolve Interval")),
        box(
          "checkaliasesurlcert",
          t("Check certificate of aliases URLs"),
          t("Verify HTTPS certificates when downloading alias URLs"),
        ),
      ])}
      {section(t("Anti DDOS"), [
        select("syncookies", t("Enable syncookies"), [
          ["", t("never (default)")],
          ["always", t("always")],
          ["adaptive", t("adaptive")],
        ]),
        ...(adaptive
          ? [
              row(
                "syncookies_adaptstart",
                t("Statetable usage"),
                <Box sx={{ display: "flex", gap: 1 }}>
                  {(
                    ["syncookies_adaptstart", "syncookies_adaptend"] as const
                  ).map((name, at) => (
                    <TextField
                      key={name}
                      size="small"
                      label={at === 0 ? t("Start (%)") : t("End (%)")}
                      value={text(form[name])}
                      onChange={(event) => onChange(name, event.target.value)}
                    />
                  ))}
                </Box>,
              ),
            ]
          : []),
      ])}
      <ActionBar>
        <Button variant="contained" disabled={busy} onClick={() => void save()}>
          {t("Save")}
        </Button>
      </ActionBar>
    </Stack>
  );
}
