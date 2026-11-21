// interfaces.php's IPv4 sections for the dynamic types: the DHCP client (its basic,
// advanced and file-override modes, each row shown in the modes the page shows it, and the
// protocol timing presets) and the Point-to-Point section (the link's ports, and the link to
// its edit page).
import FormControlLabel from "@mui/material/FormControlLabel";
import Link from "@mui/material/Link";
import Radio from "@mui/material/Radio";
import RadioGroup from "@mui/material/RadioGroup";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import { useTranslations } from "../../i18n";
import { navigate } from "../../navigation";
import {
  bits,
  CheckRow,
  Row,
  Section,
  Select,
  text,
  TextRow,
  ticked,
  type Form,
  type InterfaceSection,
} from "./common";

const TIMING = [
  "adv_dhcp_pt_timeout",
  "adv_dhcp_pt_retry",
  "adv_dhcp_pt_select_timeout",
  "adv_dhcp_pt_reboot",
  "adv_dhcp_pt_backoff_cutoff",
  "adv_dhcp_pt_initial_interval",
];

/**
 * The page's presets. Its script sets Reboot through `#adv_dhcp_pt_reboot.value`, which
 * matches nothing, so a preset never changes Reboot (upstream-php-bugs #21).
 */
function preset(name: string, saved: Form): string[] {
  switch (name) {
    case "DHCP":
      return ["60", "300", "0", "10", "120", "10"];
    case "OPNsense":
      return ["60", "15", "0", "", "", "1"];
    case "Clear":
      return ["", "", "", "", "", ""];
    default:
      return TIMING.map((key) => text(saved[key]));
  }
}

/** The DHCP client's mode, as its radios hold it. */
function mode(form: Form): string {
  if (ticked(form.adv_dhcp_config_file_override)) return "file";
  if (ticked(form.adv_dhcp_config_advanced)) return "advanced";
  return "basic";
}

export function Dhcp({
  form,
  onChange,
  saved,
}: InterfaceSection & { saved: Form }) {
  const t = useTranslations();
  const shared = { form, onChange };
  const shown = mode(form);
  const choose = (next: string) => {
    onChange(
      "adv_dhcp_config_advanced",
      next === "advanced" ? "advanced" : null,
    );
    onChange("adv_dhcp_config_file_override", next === "file" ? "file" : null);
  };
  const applyPreset = (name: string) => {
    onChange("adv_dhcp_pt_values", name);
    preset(name, saved).forEach((value, index) => {
      const key = TIMING[index];
      if (key && key !== "adv_dhcp_pt_reboot") onChange(key, value);
    });
  };
  const priorities: [string, string][] = [
    ["", t("Disabled")],
    ["1", t("Background (1, lowest)")],
    ["0", t("Best Effort (0, default)")],
    ["2", t("Excellent Effort (2)")],
    ["3", t("Critical Applications (3)")],
    ["4", t("Video (4)")],
    ["5", t("Voice (5)")],
    ["6", t("Internetwork Control (6)")],
    ["7", t("Network Control (7, highest)")],
  ];
  const timing: [string, string][] = [
    ["adv_dhcp_pt_timeout", t("Timeout")],
    ["adv_dhcp_pt_retry", t("Retry")],
    ["adv_dhcp_pt_select_timeout", t("Select Timeout")],
    ["adv_dhcp_pt_reboot", t("Reboot")],
    ["adv_dhcp_pt_backoff_cutoff", t("Backoff Cutoff")],
    ["adv_dhcp_pt_initial_interval", t("Initial Interval")],
  ];
  const basic = shown === "basic";
  const advanced = shown === "advanced";
  return (
    <Section title={t("DHCP client configuration")}>
      <Row title={t("Configuration Mode")}>
        <RadioGroup
          row
          value={shown}
          onChange={(event) => choose(event.target.value)}
        >
          <FormControlLabel
            value="basic"
            control={<Radio />}
            label={t("Basic")}
          />
          <FormControlLabel
            value="advanced"
            control={<Radio />}
            label={t("Advanced")}
          />
          <FormControlLabel
            value="file"
            control={<Radio />}
            label={t("Override")}
          />
        </RadioGroup>
      </Row>
      {basic && (
        <Row title={t("Alias IPv4 address")}>
          <Stack direction="row" spacing={1}>
            <TextField
              size="small"
              label={t("Alias IPv4 address")}
              value={text(form["alias-address"])}
              onChange={(event) =>
                onChange("alias-address", event.target.value)
              }
            />
            <Select
              label={t("Alias subnet")}
              value={text(form["alias-subnet"])}
              options={bits(32)}
              onChange={(value) => onChange("alias-subnet", value)}
            />
          </Stack>
        </Row>
      )}
      {(basic || advanced) && (
        <>
          <TextRow
            {...shared}
            name="dhcprejectfrom"
            label={t("Reject Leases From")}
          />
          <TextRow {...shared} name="dhcphostname" label={t("Hostname")} />
          <CheckRow
            {...shared}
            name="dhcpoverridemtu"
            title={t("Override MTU")}
            label=""
          />
          <Row title={t("Use VLAN priority")}>
            <Select
              label={t("Use VLAN priority")}
              value={text(form.dhcpvlanprio)}
              options={priorities}
              onChange={(value) => onChange("dhcpvlanprio", value)}
            />
          </Row>
        </>
      )}
      {advanced && (
        <>
          <Row title={t("Protocol Timing")}>
            <Stack spacing={1}>
              <Stack direction="row" spacing={1} sx={{ flexWrap: "wrap" }}>
                {timing.map(([key, label]) => (
                  <TextField
                    key={key}
                    size="small"
                    label={label}
                    value={text(form[key])}
                    onChange={(event) => onChange(key, event.target.value)}
                  />
                ))}
              </Stack>
              <RadioGroup
                row
                value={text(form.adv_dhcp_pt_values)}
                onChange={(event) => applyPreset(event.target.value)}
              >
                <FormControlLabel
                  value="DHCP"
                  control={<Radio />}
                  label={t("FreeBSD Default")}
                />
                <FormControlLabel
                  value="Clear"
                  control={<Radio />}
                  label={t("Clear")}
                />
                <FormControlLabel
                  value="OPNsense"
                  control={<Radio />}
                  label={t("OPNsense Default")}
                />
                <FormControlLabel
                  value="SavedCfg"
                  control={<Radio />}
                  label={t("Saved Cfg")}
                />
              </RadioGroup>
            </Stack>
          </Row>
          <Row title={t("Lease Requirements")}>
            <Stack spacing={1}>
              {(
                [
                  ["adv_dhcp_send_options", t("Send Options")],
                  ["adv_dhcp_request_options", t("Request Options")],
                  ["adv_dhcp_required_options", t("Require Options")],
                ] as const
              ).map(([key, label]) => (
                <TextField
                  key={key}
                  size="small"
                  label={label}
                  value={text(form[key])}
                  onChange={(event) => onChange(key, event.target.value)}
                />
              ))}
            </Stack>
          </Row>
          <TextRow
            {...shared}
            name="adv_dhcp_option_modifiers"
            label={t("Option Modifiers")}
          />
        </>
      )}
      {shown === "file" && (
        <TextRow
          {...shared}
          name="adv_dhcp_config_file_override_path"
          label={t("Configuration File Override")}
        />
      )}
    </Section>
  );
}

export function Ppp({ form, pppid }: InterfaceSection & { pppid: number }) {
  const t = useTranslations();
  const href = `/interfaces_ppps_edit.php?id=${String(pppid)}`;
  const [before, after] = t(
    "%sClick here%s for PPP-specific configuration options.  Save first if you made changes.",
  ).split("%sClick here%s");
  return (
    <Section title={t("Point-to-Point configuration")}>
      <Row title={t("Modem Port")}>{text(form.ports)}</Row>
      <Row title={t("Advanced")}>
        {before}
        <Link
          href={href}
          onClick={(event) => {
            event.preventDefault();
            navigate(href);
          }}
        >
          {t("Click here")}
        </Link>
        {after}
      </Row>
    </Section>
  );
}
