// interfaces.php's wireless sections: the settings the radio's clones share (standard,
// protection, power, channel, antennas, regulatory) and the network's own (mode, SSID, WEP,
// WPA, 802.1X), each row shown as the page's script shows it for the mode and the boxes.
import FormControlLabel from "@mui/material/FormControlLabel";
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
  type Form,
  type InterfaceSection,
} from "./common";

export interface Radio {
  base: string;
  modes: Record<string, string[]>;
  channel_info: Record<string, string>;
  hostap: boolean;
  adhoc: boolean;
  antennas: string[];
  regdomains: [string, string][];
  countries: [string, string, string][];
  cas: [string, string][];
  certs: [string, string][];
}

/** The channel select: Auto, then each channel with its standards and its power. */
export function channels(radio: Radio, auto: string): [string, string][] {
  const byChannel = new Map<string, string[]>();
  for (const [standard, list] of Object.entries(radio.modes))
    for (const channel of list)
      byChannel.set(channel, [...(byChannel.get(channel) ?? []), standard]);
  const sorted = [...byChannel.entries()].sort(
    ([a], [b]) => Number(a) - Number(b),
  );
  return [
    ["0", auto],
    ...sorted.map(([channel, standards]): [string, string] => {
      const info = radio.channel_info[channel];
      return [
        channel,
        `${channel} - ${standards.join(", ")}${info ? ` (${info})` : ""}`,
      ];
    }),
  ];
}

/** The selects' and fields' values as the stock form starts them. */
export function wirelessDefaults(form: Form, radio: Radio) {
  const choose = (key: string, options: string[]) => {
    if (!options.includes(text(form[key]))) form[key] = options[0] ?? "";
  };
  choose("standard", Object.keys(radio.modes));
  if (!("11g" in radio.modes)) form.protmode = "off";
  else choose("protmode", ["off", "cts", "rtscts"]);
  choose("txpower", [
    "",
    ...Array.from({ length: 99 }, (_, i) => String(99 - i)),
  ]);
  choose(
    "channel",
    channels(radio, "").map(([value]) => value),
  );
  choose("mode", [
    "bss",
    ...(radio.adhoc ? ["adhoc"] : []),
    ...(radio.hostap ? ["hostap"] : []),
  ]);
  choose("regdomain", ["", ...radio.regdomains.map(([id]) => id)]);
  choose("regcountry", ["", ...radio.countries.map(([id]) => id)]);
  choose("reglocation", ["", "indoor", "outdoor", "anywhere"]);
  choose("wpa_mode", ["1", "2", "3"]);
  choose("wpa_key_mgmt", ["WPA-PSK", "WPA-EAP", "WPA-PSK WPA-EAP"]);
  choose("wpa_eap_method", ["PEAP", "TLS", "TTLS"]);
  choose("wpa_eap_p2_auth", ["MD5", "MSCHAPv2"]);
  choose("wpa_eap_cacertref", ["", ...radio.cas.map(([ref]) => ref)]);
  choose("wpa_eap_cltcertref", ["", ...radio.certs.map(([ref]) => ref)]);
  choose("auth_algs", ["1", "2", "3"]);
  choose("wpa_pairwise", ["CCMP TKIP", "CCMP", "TKIP"]);
  if (!text(form.wpa_group_rekey)) form.wpa_group_rekey = "60";
  if (!text(form.wpa_gmk_rekey)) form.wpa_gmk_rekey = "3600";
}

export function Wireless({
  form,
  onChange,
  radio,
}: InterfaceSection & { radio: Radio }) {
  const t = useTranslations();
  const shared = { form, onChange };
  const mode = text(form.mode);
  const wpa = ticked(form.wpa_enable);
  const ap = mode === "hostap";
  const eap = wpa && text(form.wpa_key_mgmt) === "WPA-EAP" && mode === "bss";
  const pick = (name: string, label: string, options: [string, string][]) => (
    <Row title={label}>
      <Select
        label={label}
        value={text(form[name])}
        options={options}
        onChange={(value) => onChange(name, value)}
      />
    </Row>
  );
  const antennas: [string, string, [string, string][]][] = [
    [
      "diversity",
      t("Diversity"),
      [
        ["", t("Default")],
        ["0", t("Off")],
        ["1", t("On")],
      ],
    ],
    [
      "txantenna",
      t("Transmit antenna"),
      [
        ["", t("Default")],
        ["0", t("Auto")],
        ["1", t("#1")],
        ["2", t("#2")],
      ],
    ],
    [
      "rxantenna",
      t("Receive antenna"),
      [
        ["", t("Default")],
        ["0", t("Auto")],
        ["1", t("#1")],
        ["2", t("#2")],
      ],
    ],
  ];
  const n = "11ng" in radio.modes || "11na" in radio.modes;
  return (
    <>
      <Section
        title={`${t("Common wireless configuration - Settings apply to all wireless networks on")} ${radio.base}`}
      >
        <CheckRow
          {...shared}
          name="persistcommonwireless"
          title={t("Persist common settings")}
          label=""
        />
        {pick(
          "standard",
          t("Standard"),
          Object.keys(radio.modes).map((standard) => [
            standard,
            `802.${standard}`,
          ]),
        )}
        {"11g" in radio.modes &&
          pick("protmode", `802.11g OFDM ${t("Protection Mode")}`, [
            ["off", t("Protection mode off")],
            ["cts", t("Protection mode CTS to self")],
            ["rtscts", t("Protection mode RTS and CTS")],
          ])}
        {pick("txpower", t("Transmit power"), [
          ["", t("default")],
          ...Array.from({ length: 99 }, (_, i): [string, string] => [
            String(99 - i),
            String(99 - i),
          ]),
        ])}
        {pick("channel", t("Channel"), channels(radio, t("Auto")))}
        {radio.antennas.length > 0 && (
          <Row title={t("Antenna settings")}>
            <Stack direction="row" spacing={1}>
              {antennas
                .filter(([name]) => radio.antennas.includes(name))
                .map(([name, label, options]) => (
                  <Select
                    key={name}
                    label={label}
                    value={text(form[name])}
                    options={options}
                    onChange={(value) => onChange(name, value)}
                  />
                ))}
            </Stack>
          </Row>
        )}
        <Row title={t("Regulatory settings")}>
          <Stack spacing={1}>
            <Select
              label={t("Regulatory domain")}
              value={text(form.regdomain)}
              options={[["", t("Default")], ...radio.regdomains]}
              onChange={(value) => onChange("regdomain", value)}
            />
            <Select
              label={t(
                "Country (listed with country code and regulatory domain)",
              )}
              value={text(form.regcountry)}
              options={[
                ["", t("Default")],
                ...radio.countries.map(([id, name, rd]): [string, string] => [
                  id,
                  `${name} (${id} ${rd.toUpperCase()})`,
                ]),
              ]}
              onChange={(value) => onChange("regcountry", value)}
            />
            <Select
              label={t("Location")}
              value={text(form.reglocation)}
              options={[
                ["", t("Default")],
                ["indoor", t("Indoor")],
                ["outdoor", t("Outdoor")],
                ["anywhere", t("Anywhere")],
              ]}
              onChange={(value) => onChange("reglocation", value)}
            />
          </Stack>
        </Row>
      </Section>
      <Section title={t("Network-specific wireless configuration")}>
        {pick("mode", t("Mode"), [
          ["bss", t("Infrastructure (BSS)")],
          ...(radio.adhoc
            ? [["adhoc", t("Ad-hoc (IBSS)")] as [string, string]]
            : []),
          ...(radio.hostap
            ? [["hostap", t("Access Point")] as [string, string]]
            : []),
        ])}
        <TextRow {...shared} name="ssid" label={t("SSID")} />
        {n &&
          pick("puremode", t("Minimum standard"), [
            ["any", t("Any")],
            ...("11g" in radio.modes
              ? [["11g", t("802.11g")] as [string, string]]
              : []),
            ["11n", t("802.11n")],
          ])}
        {!n && "11g" in radio.modes && (
          <CheckRow
            {...shared}
            name="puremode"
            title={t("802.11g only")}
            label=""
          />
        )}
        {ap && (
          <CheckRow
            {...shared}
            name="apbridge_enable"
            title={t("Allow intra-BSS communication")}
            label=""
          />
        )}
        <CheckRow
          {...shared}
          name="wme_enable"
          title={t("Enable WME")}
          label=""
        />
        {(ap || mode === "adhoc") && (
          <CheckRow
            {...shared}
            name="hidessid_enable"
            title={t("Enable Hide SSID")}
            label=""
          />
        )}
        <CheckRow
          {...shared}
          name="wep_enable"
          title={t("WEP")}
          label={t("Enable WEP")}
        />
        {ticked(form.wep_enable) && (
          <Row title={t("TX key")}>
            <RadioGroup
              value={text(form.txkey)}
              onChange={(event) => onChange("txkey", event.target.value)}
            >
              {[1, 2, 3, 4].map((at) => (
                <Stack key={at} direction="row" spacing={1}>
                  <TextField
                    size="small"
                    label={t(`Key ${String(at)}:`)}
                    value={text(form[`key${String(at)}`])}
                    onChange={(event) =>
                      onChange(`key${String(at)}`, event.target.value)
                    }
                  />
                  <FormControlLabel
                    value={String(at)}
                    control={<Radio />}
                    label=""
                  />
                </Stack>
              ))}
            </RadioGroup>
          </Row>
        )}
        <CheckRow
          {...shared}
          name="wpa_enable"
          title={t("WPA")}
          label={t("Enable WPA")}
        />
        {eap && (
          <TextRow {...shared} name="identity" label={t("WPA EAP Identity")} />
        )}
        {wpa && (
          <>
            <TextRow
              {...shared}
              name="passphrase"
              label={t("WPA Pre-Shared Key/EAP Password")}
            />
            {pick("wpa_mode", t("WPA Mode"), [
              ["1", t("WPA")],
              ["2", t("WPA2")],
              ["3", t("Both")],
            ])}
            {pick("wpa_key_mgmt", t("WPA Key Management Mode"), [
              ["WPA-PSK", t("Pre-Shared Key")],
              ["WPA-EAP", t("Extensible Authentication Protocol (EAP)")],
              ["WPA-PSK WPA-EAP", t("Both")],
            ])}
          </>
        )}
        {eap && (
          <>
            {pick("wpa_eap_method", t("EAP Method"), [
              [
                "PEAP",
                t("Protected Extensible Authentication Protocol (PEAP)"),
              ],
              ["TLS", t("Transport Layer Security (TLS)")],
              ["TTLS", t("Tunneled Transport Layer Security (TTLS)")],
            ])}
            {pick("wpa_eap_p2_auth", t("EAP Phase 2 Authentication"), [
              ["MD5", t("MD5")],
              ["MSCHAPv2", t("MSCHAPv2")],
            ])}
            {pick("wpa_eap_cacertref", t("EAP TLS CA Certificate"), [
              ["", t("Do not verify server")],
              ...radio.cas,
            ])}
            {pick("wpa_eap_cltcertref", t("EAP TLS Client Certificate"), [
              ["", t("none")],
              ...radio.certs,
            ])}
          </>
        )}
        {ap &&
          pick("auth_algs", t("Access Point Authentication"), [
            ["1", t("Open System Authentication")],
            ["2", t("Shared Key Authentication")],
            ["3", t("Both")],
          ])}
        {wpa && (
          <>
            {pick("wpa_pairwise", t("WPA Pairwise"), [
              ["CCMP TKIP", t("Both")],
              ["CCMP", t("AES (recommended)")],
              ["TKIP", t("TKIP")],
            ])}
            <TextRow
              {...shared}
              name="wpa_group_rekey"
              label={t("Key Rotation")}
            />
            <TextRow
              {...shared}
              name="wpa_gmk_rekey"
              label={t("Master Key Regeneration")}
            />
            <CheckRow
              {...shared}
              name="wpa_strict_rekey"
              title={t("Strict Key Regeneration")}
              label=""
            />
          </>
        )}
        {ap && wpa && (
          <CheckRow
            {...shared}
            name="ieee8021x"
            title={t("Enable IEEE802.1X Authentication")}
            label=""
          />
        )}
        {ap && wpa && ticked(form.ieee8021x) && (
          <>
            <TextRow
              {...shared}
              name="auth_server_addr"
              label={t("802.1X Server IP Address")}
            />
            <TextRow
              {...shared}
              name="auth_server_port"
              label={t("802.1X Server Port")}
            />
            <TextRow
              {...shared}
              name="auth_server_shared_secret"
              label={t("802.1X Server Shared Secret")}
            />
            <TextRow
              {...shared}
              name="auth_server_addr2"
              label={t("802.1X Server IP Address (2)")}
            />
            <TextRow
              {...shared}
              name="auth_server_port2"
              label={t("802.1X Server Port (2)")}
            />
            <TextRow
              {...shared}
              name="auth_server_shared_secret2"
              label={t("802.1X Server Shared Secret (2)")}
            />
          </>
        )}
      </Section>
    </>
  );
}
