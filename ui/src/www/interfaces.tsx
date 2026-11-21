// www/interfaces.php: an assigned interface's own page, over /ferrowall/www/interfaces.php.
// Its basic configuration; once enabled, the generic settings, the hardware ones (for a
// physical device) and the section of each chosen configuration type, as the page's script
// shows them. A save comes back to the page, with the pending Apply's banner; an interface
// that isn't assigned goes to the assignments, as the page's redirect.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import { useEffect, useState } from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { navigate, useLocation } from "../navigation";
import { FailedSteps } from "./FailedSteps";
import { InputErrors } from "./InputErrors";
import { Dhcp, Ppp } from "./interfaces/ipv4";
import { Dhcp6, PD_LENGTHS, SixRd, Track } from "./interfaces/ipv6";
import { Wireless, wirelessDefaults, type Radio } from "./interfaces/wireless";
import {
  bits,
  CheckRow,
  posted,
  Row,
  Section,
  Select,
  text,
  TextRow,
  ticked,
  type Form,
  type InterfaceSection,
} from "./interfaces/common";

const PAGE = "/ferrowall/www/interfaces.php";

interface Data {
  if: string;
  pconfig: Form;
  types4: [string, string][];
  types6: [string, string][];
  gateways4: [string, string][];
  gateways6: [string, string][];
  media: string[];
  hardware: boolean;
  mymac: string | null;
  pppid: number;
  track6: [string, string][];
  wireless?: Radio | null;
  dirty: boolean;
}

interface Answer {
  result?: string;
  location?: string;
  redirect?: string;
  input_errors?: string[];
  failed_steps?: string[];
}

/** The selects' values as a browser has them: an option the select lacks is its first. */
function withSelects(data: Data): Form {
  const form = { ...data.pconfig };
  const choose = (key: string, options: string[]) => {
    if (!options.includes(text(form[key]))) form[key] = options[0] ?? "";
  };
  choose(
    "subnet",
    bits(32).map(([value]) => value),
  );
  choose(
    "subnetv6",
    bits(128).map(([value]) => value),
  );
  choose("gateway", ["none", ...data.gateways4.map(([name]) => name)]);
  choose("gatewayv6", ["none", ...data.gateways6.map(([name]) => name)]);
  if (data.hardware) choose("disablevlanhwfilter", ["0", "1", "2"]);
  choose(
    "alias-subnet",
    bits(32).map(([value]) => value),
  );
  choose("dhcpvlanprio", ["", "1", "0", "2", "3", "4", "5", "6", "7"]);
  choose("dhcp6vlanprio", ["", "1", "0", "2", "3", "4", "5", "6", "7"]);
  choose("dhcp6-ia-pd-len", [...PD_LENGTHS.map(([value]) => value), "none"]);
  choose(
    "prefix-6rd-v4plen",
    Array.from({ length: 33 }, (_, bits) => String(bits)),
  );
  const parents = (data.track6 ?? []).map(([name]) => name);
  choose("track6-interface", parents);
  choose("idassoc6-interface", parents);
  if (data.wireless) wirelessDefaults(form, data.wireless);
  // The presets' radio starts at "Saved Cfg", whatever was saved.
  form.adv_dhcp_pt_values = "SavedCfg";
  return form;
}

function Generic({ form, onChange, data }: InterfaceSection & { data: Data }) {
  const t = useTranslations();
  const shared = { form, onChange };
  const media = text(form.media);
  const chosen = media ? `${media} ${text(form.mediaopt)}`.trim() : "";
  return (
    <Section title={t("Generic configuration")}>
      <CheckRow
        {...shared}
        name="blockpriv"
        title={t("Block private networks")}
        label=""
      />
      <CheckRow
        {...shared}
        name="blockbogons"
        title={t("Block bogon networks")}
        label=""
      />
      <Row title={t("IPv4 Configuration Type")}>
        <Select
          label={t("IPv4 Configuration Type")}
          value={text(form.type)}
          options={data.types4}
          onChange={(value) => onChange("type", value)}
        />
      </Row>
      <Row title={t("IPv6 Configuration Type")}>
        <Select
          label={t("IPv6 Configuration Type")}
          value={text(form.type6)}
          options={data.types6}
          onChange={(value) => onChange("type6", value)}
        />
      </Row>
      <Row title={t("MAC address")}>
        <TextField
          size="small"
          label={t("MAC address")}
          value={text(form.spoofmac)}
          onChange={(event) => onChange("spoofmac", event.target.value)}
        />
        {data.mymac && (
          <Box>
            <Button
              size="small"
              onClick={() => onChange("spoofmac", data.mymac)}
            >
              {t("Insert my currently connected MAC address (use with care)")}
            </Button>
          </Box>
        )}
      </Row>
      <CheckRow
        {...shared}
        name="promisc"
        title={t("Promiscuous mode")}
        label=""
      />
      <TextRow {...shared} name="mtu" label={t("MTU")} />
      <TextRow {...shared} name="mss" label={t("MSS")} />
      {data.media.length > 1 && (
        <Row title={t("Speed and duplex")}>
          <Select
            label={t("Speed and duplex")}
            value={data.media.includes(chosen) ? chosen : ""}
            options={[
              ["", t("Default (no preference, typically autoselect)")],
              ...data.media.map((option): [string, string] => [option, option]),
            ]}
            onChange={(value) => onChange("mediaopt", value)}
          />
        </Row>
      )}
      <CheckRow
        {...shared}
        name="gateway_interface"
        title={t("Dynamic gateway policy")}
        label={t(
          "This interface does not require an intermediate system to act as a gateway",
        )}
      />
    </Section>
  );
}

function Hardware({ form, onChange }: InterfaceSection) {
  const t = useTranslations();
  const shared = { form, onChange };
  return (
    <Section title={t("Hardware settings")}>
      <CheckRow
        {...shared}
        name="hw_settings_overwrite"
        title={t("Overwrite global settings")}
        label={t(
          "Overwrite custom interface hardware settings with settings specified below",
        )}
      />
      {ticked(form.hw_settings_overwrite) && (
        <>
          <CheckRow
            {...shared}
            name="disablechecksumoffloading"
            title={t("Hardware CRC")}
            label={t("Disable hardware checksum offload")}
          />
          <CheckRow
            {...shared}
            name="disablesegmentationoffloading"
            title={t("Hardware TSO")}
            label={t("Disable hardware TCP segmentation offload")}
          />
          <CheckRow
            {...shared}
            name="disablelargereceiveoffloading"
            title={t("Hardware LRO")}
            label={t("Disable hardware large receive offload")}
          />
          <Row title={t("VLAN Hardware Filtering")}>
            <Select
              label={t("VLAN Hardware Filtering")}
              value={text(form.disablevlanhwfilter)}
              options={[
                ["0", t("Enable VLAN Hardware Filtering")],
                ["1", t("Disable VLAN Hardware Filtering")],
                ["2", t("Leave default")],
              ]}
              onChange={(value) => onChange("disablevlanhwfilter", value)}
            />
          </Row>
        </>
      )}
    </Section>
  );
}

/** The static IPv4 or IPv6 section: the address and its prefix length, and the gateway. */
function Static({
  form,
  onChange,
  v6,
  gateways,
}: InterfaceSection & { v6: boolean; gateways: [string, string][] }) {
  const t = useTranslations();
  const [address, subnet, gateway] = v6
    ? ["ipaddrv6", "subnetv6", "gatewayv6"]
    : ["ipaddr", "subnet", "gateway"];
  return (
    <Section
      title={
        v6 ? t("Static IPv6 configuration") : t("Static IPv4 configuration")
      }
    >
      <Row title={v6 ? t("IPv6 address") : t("IPv4 address")}>
        <Stack direction="row" spacing={1}>
          <TextField
            size="small"
            label={v6 ? t("IPv6 address") : t("IPv4 address")}
            value={text(form[address])}
            onChange={(event) => onChange(address, event.target.value)}
          />
          <Select
            label={t("Subnet bit count")}
            value={text(form[subnet])}
            options={bits(v6 ? 128 : 32)}
            onChange={(value) => onChange(subnet, value)}
          />
        </Stack>
      </Row>
      <Row title={v6 ? t("IPv6 gateway rules") : t("IPv4 gateway rules")}>
        <Select
          label={v6 ? t("IPv6 gateway rules") : t("IPv4 gateway rules")}
          value={text(form[gateway])}
          options={[["none", t("Disabled")], ...gateways]}
          onChange={(value) => onChange(gateway, value)}
        />
      </Row>
    </Section>
  );
}

export function Interfaces() {
  const t = useTranslations();
  const { path } = useLocation();
  const query = path.includes("?") ? path.slice(path.indexOf("?")) : "";
  const [data, setData] = useState<Data>();
  const [form, setForm] = useState<Form>();
  const [errors, setErrors] = useState<string[]>();
  const [failure, setFailure] = useState<string>();
  const [failedSteps, setFailedSteps] = useState<string[]>();
  const [busy, setBusy] = useState(false);
  const [loaded, setLoaded] = useState(0);

  useEffect(() => {
    call<Data & Answer>("GET", `${PAGE}${query}`).then(
      (found) => {
        if (found.redirect) {
          navigate(found.redirect);
          return;
        }
        setData(found);
        setForm(withSelects(found));
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, [query, loaded]);

  if (!data || !form)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );

  const onChange = (key: string, value: unknown) =>
    setForm((current) => ({ ...current, [key]: value }));
  const send = async (body: Record<string, string>) => {
    setBusy(true);
    setFailure(undefined);
    setFailedSteps(undefined);
    try {
      const answer = await call<Answer>("POST", `${PAGE}${query}`, body);
      if (answer.redirect) navigate(answer.redirect);
      else if (answer.result === "failed") setErrors(answer.input_errors);
      else {
        setErrors(undefined);
        setFailedSteps(answer.failed_steps);
        if (answer.location && answer.location !== path)
          navigate(answer.location);
        setLoaded((count) => count + 1);
      }
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };
  const save = () => send({ ...posted(form), if: data.if, Submit: "Save" });
  const apply = () => send({ apply: "Apply changes", if: data.if });
  const shared = { form, onChange };
  const descr = text(data.pconfig.descr);

  return (
    <Stack spacing={2}>
      {data.dirty && (
        <Alert
          severity="info"
          action={
            <Button
              variant="contained"
              size="small"
              onClick={() => void apply()}
            >
              {t("Apply changes")}
            </Button>
          }
        >
          {t("The %s configuration has been changed.").replace("%s", descr)}
          <br />
          {t("You must apply the changes in order for them to take effect.")}
          <br />
          {t(
            "Don't forget to adjust the DHCP Server range if needed after applying.",
          )}
        </Alert>
      )}
      {errors && <InputErrors errors={errors} />}
      <FailedSteps steps={failedSteps} />
      {failure && <Alert severity="error">{failure}</Alert>}
      {busy && <LinearProgress />}
      <Section title={t("Basic configuration")}>
        <CheckRow
          {...shared}
          name="enable"
          title={t("Enable")}
          label={t("Enable Interface")}
        />
        <CheckRow
          {...shared}
          name="lock"
          title={t("Lock")}
          label={t("Prevent interface removal")}
        />
        <Row title={t("Identifier")}>{data.if}</Row>
        <Row title={t("Device")}>{text(data.pconfig.if)}</Row>
        <TextRow
          {...shared}
          name="descr"
          label={t("Description")}
          help={t("Enter a description (name) for the interface here.")}
        />
      </Section>
      {ticked(form.enable) && (
        <>
          <Generic {...shared} data={data} />
          {data.hardware && <Hardware {...shared} />}
          {text(form.type) === "dhcp" && (
            <Dhcp {...shared} saved={data.pconfig} />
          )}
          {["ppp", "pppoe", "pptp", "l2tp"].includes(text(form.type)) && (
            <Ppp {...shared} pppid={data.pppid} />
          )}
          {text(form.type) === "staticv4" && (
            <Static {...shared} v6={false} gateways={data.gateways4} />
          )}
          {text(form.type6) === "dhcp6" && <Dhcp6 {...shared} />}
          {text(form.type6) === "6rd" && <SixRd {...shared} />}
          {(text(form.type6) === "track6" ||
            text(form.type6) === "idassoc6") && (
            <Track
              {...shared}
              kind={text(form.type6) === "track6" ? "track6" : "idassoc6"}
              parents={data.track6 ?? []}
            />
          )}
          {text(form.type6) === "staticv6" && (
            <Static {...shared} v6 gateways={data.gateways6} />
          )}
          {data.wireless && <Wireless {...shared} radio={data.wireless} />}
        </>
      )}
      <Box>
        <Button variant="contained" disabled={busy} onClick={() => void save()}>
          {t("Save")}
        </Button>{" "}
        <Button variant="outlined" onClick={() => navigate("/interfaces.php")}>
          {t("Cancel")}
        </Button>
      </Box>
    </Stack>
  );
}
