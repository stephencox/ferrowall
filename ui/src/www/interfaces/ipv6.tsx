// interfaces.php's IPv6 sections: the DHCPv6 client (its basic, advanced and file-override
// modes, as the page's script shows them), the 6RD tunnel, and tracking a dynamic
// interface's prefix (track6, and the identity association, which shares its fields).
import Checkbox from "@mui/material/Checkbox";
import FormControlLabel from "@mui/material/FormControlLabel";
import InputAdornment from "@mui/material/InputAdornment";
import Radio from "@mui/material/Radio";
import RadioGroup from "@mui/material/RadioGroup";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import { useTranslations } from "../../i18n";
import {
  CheckRow,
  Row,
  Section,
  Select,
  text,
  TextRow,
  ticked,
  type InterfaceSection,
} from "./common";

/** The delegated prefix sizes the page offers: the bits each leaves, as /64 to /48. */
export const PD_LENGTHS: [string, string][] = [
  ...Array.from({ length: 17 }, (_, bits): [string, string] => [
    String(bits),
    String(64 - bits),
  ]),
];

export const PRIORITIES = (t: (text: string) => string): [string, string][] => [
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

function Fields({
  form,
  onChange,
  fields,
}: InterfaceSection & { fields: [string, string][] }) {
  return (
    <Stack direction="row" spacing={1} sx={{ flexWrap: "wrap" }}>
      {fields.map(([key, label]) => (
        <TextField
          key={key}
          size="small"
          label={label}
          value={text(form[key])}
          onChange={(event) => onChange(key, event.target.value)}
        />
      ))}
    </Stack>
  );
}

function HexRow({
  form,
  onChange,
  name,
  label,
}: InterfaceSection & { name: string; label: string }) {
  return (
    <Row title={label}>
      <TextField
        size="small"
        label={label}
        value={text(form[name])}
        onChange={(event) => onChange(name, event.target.value)}
        slotProps={{
          input: {
            startAdornment: (
              <InputAdornment position="start">0x</InputAdornment>
            ),
          },
        }}
      />
    </Row>
  );
}

export function Dhcp6({ form, onChange }: InterfaceSection) {
  const t = useTranslations();
  const shared = { form, onChange };
  const mode = ticked(form.adv_dhcp6_config_file_override)
    ? "file"
    : ticked(form.adv_dhcp6_config_advanced)
      ? "advanced"
      : "basic";
  const choose = (next: string) => {
    onChange(
      "adv_dhcp6_config_advanced",
      next === "advanced" ? "advanced" : null,
    );
    onChange("adv_dhcp6_config_file_override", next === "file" ? "file" : null);
  };
  const basic = mode === "basic";
  return (
    <Section title={t("DHCPv6 client configuration")}>
      <Row title={t("Use VLAN priority")}>
        <Select
          label={t("Use VLAN priority")}
          value={text(form.dhcp6vlanprio)}
          options={PRIORITIES(t)}
          onChange={(value) => onChange("dhcp6vlanprio", value)}
        />
      </Row>
      <Row title={t("Configuration Mode")}>
        <RadioGroup
          row
          value={mode}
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
        <>
          <Row title={t("Prefix delegation size")}>
            <Select
              label={t("Prefix delegation size")}
              value={text(form["dhcp6-ia-pd-len"])}
              options={[...PD_LENGTHS, ["none", t("None")]]}
              onChange={(value) => onChange("dhcp6-ia-pd-len", value)}
            />
          </Row>
          <CheckRow
            {...shared}
            name="dhcp6prefixonly"
            title={t("Request prefix only")}
            label={t(
              "Only request an IPv6 prefix; do not request an IPv6 address.",
            )}
          />
          <CheckRow
            {...shared}
            name="dhcp6_request_dns"
            title={t("Request DNS configuration")}
            label={t("Request DNS configuration from the server.")}
          />
          <CheckRow
            {...shared}
            name="dhcp6-ia-pd-send-hint"
            title={t("Send prefix hint")}
            label={t(
              "Send an IPv6 prefix hint to indicate the desired prefix size for delegation",
            )}
          />
          <CheckRow
            {...shared}
            name="dhcp6_rapid_commit"
            title={t("Send rapid commit")}
            label={t(
              "Send a rapid-commit option in solicit messages and wait for an immediate reply instead of advertisements.",
            )}
          />
        </>
      )}
      <HexRow
        {...shared}
        name="dhcp6-prefix-id--hex"
        label={t("Optional prefix ID")}
      />
      <HexRow
        {...shared}
        name="dhcp6_ifid--hex"
        label={t("Optional interface ID")}
      />
      {basic && (
        <TextRow
          {...shared}
          name="dhcp6_assoc_pd"
          label={t("Optional prefix IAID")}
        />
      )}
      {mode === "advanced" && (
        <>
          <Row title={t("Interface Statement")}>
            <Fields
              {...shared}
              fields={[
                [
                  "adv_dhcp6_interface_statement_send_options",
                  t("Send Options"),
                ],
                [
                  "adv_dhcp6_interface_statement_request_options",
                  t("Request Options"),
                ],
                ["adv_dhcp6_interface_statement_script", t("Script")],
              ]}
            />
            <FormControlLabel
              control={
                <Checkbox
                  checked={ticked(
                    form.adv_dhcp6_interface_statement_information_only_enable,
                  )}
                  onChange={(event) =>
                    onChange(
                      "adv_dhcp6_interface_statement_information_only_enable",
                      event.target.checked,
                    )
                  }
                />
              }
              label={t("Information Only")}
            />
          </Row>
          {(["address", "prefix"] as const).map((part) => (
            <Row key={part} title={t("Identity Association")}>
              <FormControlLabel
                control={
                  <Checkbox
                    checked={ticked(
                      form[`adv_dhcp6_id_assoc_statement_${part}_enable`],
                    )}
                    onChange={(event) =>
                      onChange(
                        `adv_dhcp6_id_assoc_statement_${part}_enable`,
                        event.target.checked,
                      )
                    }
                  />
                }
                label={
                  part === "address"
                    ? t("Non-Temporary Address Allocation")
                    : t("Prefix Delegation")
                }
              />
              {ticked(form[`adv_dhcp6_id_assoc_statement_${part}_enable`]) && (
                <Fields
                  {...shared}
                  fields={[
                    [`adv_dhcp6_id_assoc_statement_${part}_id`, t("ID")],
                    [
                      `adv_dhcp6_id_assoc_statement_${part}`,
                      part === "address" ? t("IPv6-address") : t("IPv6-Prefix"),
                    ],
                    [
                      `adv_dhcp6_id_assoc_statement_${part}_pltime`,
                      t("Preferred Lifetime"),
                    ],
                    [
                      `adv_dhcp6_id_assoc_statement_${part}_vltime`,
                      t("Valid Time"),
                    ],
                  ]}
                />
              )}
            </Row>
          ))}
          <Row title={t("Prefix Interface")}>
            <Fields
              {...shared}
              fields={[
                [
                  "adv_dhcp6_prefix_interface_statement_sla_len",
                  t("Site-Level Aggregation Length"),
                ],
              ]}
            />
          </Row>
          <Row title={t("Authentication")}>
            <Fields
              {...shared}
              fields={[
                ["adv_dhcp6_authentication_statement_authname", t("authname")],
                ["adv_dhcp6_authentication_statement_protocol", t("protocol")],
                [
                  "adv_dhcp6_authentication_statement_algorithm",
                  t("Algorithm"),
                ],
                ["adv_dhcp6_authentication_statement_rdm", t("rdm")],
              ]}
            />
          </Row>
          <Row title={t("Keyinfo")}>
            <Fields
              {...shared}
              fields={[
                ["adv_dhcp6_key_info_statement_keyname", t("keyname")],
                ["adv_dhcp6_key_info_statement_realm", t("realm")],
                ["adv_dhcp6_key_info_statement_keyid", t("keyid")],
                ["adv_dhcp6_key_info_statement_secret", t("secret")],
                ["adv_dhcp6_key_info_statement_expire", t("expire")],
              ]}
            />
          </Row>
        </>
      )}
      {mode === "file" && (
        <TextRow
          {...shared}
          name="adv_dhcp6_config_file_override_path"
          label={t("Configuration File Override")}
        />
      )}
    </Section>
  );
}

export function SixRd({ form, onChange }: InterfaceSection) {
  const t = useTranslations();
  const shared = { form, onChange };
  return (
    <Section title={t("6RD Rapid Deployment")}>
      <TextRow {...shared} name="prefix-6rd" label={t("6RD prefix")} />
      <TextRow {...shared} name="gateway-6rd" label={t("6RD Border Relay")} />
      <Row title={t("6RD IPv4 Prefix length")}>
        <Select
          label={t("6RD IPv4 Prefix length")}
          value={text(form["prefix-6rd-v4plen"])}
          options={Array.from({ length: 33 }, (_, bits): [string, string] => [
            String(bits),
            `${String(bits)} ${t("bits")}`,
          ])}
          onChange={(value) => onChange("prefix-6rd-v4plen", value)}
        />
      </Row>
      <TextRow
        {...shared}
        name="prefix-6rd-v4addr"
        label={t("6RD IPv4 Prefix address")}
      />
    </Section>
  );
}

/** track6 or the identity association: the same settings, named after the type. */
export function Track({
  form,
  onChange,
  kind,
  parents,
}: InterfaceSection & {
  kind: "track6" | "idassoc6";
  parents: [string, string][];
}) {
  const t = useTranslations();
  const shared = { form, onChange };
  return (
    <Section
      title={
        kind === "track6"
          ? t("Track IPv6 Interface")
          : t("IPv6 Identity Association")
      }
    >
      <Row title={t("Parent interface")}>
        <Select
          label={t("Parent interface")}
          value={text(form[`${kind}-interface`])}
          options={parents}
          onChange={(value) => onChange(`${kind}-interface`, value)}
        />
      </Row>
      <HexRow
        {...shared}
        name={`${kind}-prefix-id--hex`}
        label={t("Assign prefix ID")}
      />
      <TextRow
        {...shared}
        name={`${kind}_prefix_range`}
        label={t("Reserved prefix range")}
      />
      <HexRow
        {...shared}
        name={`${kind}_ifid--hex`}
        label={t("Optional interface ID")}
      />
      <TextRow
        {...shared}
        name={`${kind}_assoc_pd`}
        label={t("Optional prefix IAID")}
      />
      {kind === "track6" && (
        <CheckRow
          {...shared}
          name="dhcpd6track6allowoverride"
          title={t("Manual configuration")}
          label={t(
            "Allow manual adjustment of DHCPv6 and Router Advertisements",
          )}
        />
      )}
    </Section>
  );
}
