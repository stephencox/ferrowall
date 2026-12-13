// general.volt's Peer generator tab (dialogConfigBuilder), as 26.7.11 has it. Each time
// the tab is shown it starts over (`configbuilder_new()`): a new peer's defaults
// (`client/get_client_builder`, whose instance choice, set as setFormData() sets it,
// fetches that instance's details), a fresh PSK (`client/psk`) and key pair
// (`server/key_pair`), and "Store private key" off. Choosing an instance fills the
// address, DNS, endpoint and allowed IPs (the instance's, else `0.0.0.0/0,::/0`) from
// `client/get_server_info`. The client config is rebuilt from the fields on every change,
// line by line as `buildPeerConfig()` builds it, with its QR code in a row of its own.
// Save posts the peer (`client/add_client_builder`, the address as its tunnel address,
// whose error is shown on the address, the private key only when it is to be stored),
// saves the instance's endpoint, DNS and allowed IPs when they were changed
// (`server/set_server`), and starts over; Cancel goes back to the peers. A stored peer
// opened from the Peers grid ("Open in peer generator") is shown instead: its keys,
// address and instance loaded, every input hidden, its name read-only.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useState,
} from "react";
import { call } from "../../api";
import { ActionBar } from "../../forms/ActionBar";
import { describe } from "../../forms/describe";
import { Field } from "../../forms/Field";
import {
  FormBody,
  type FieldRenderer,
  type Messages,
  type Shown,
  type View,
} from "../../forms/FormBody";
import { fromModel, type ModelData } from "../../forms/model";
import type { FieldValue, FormDefinition } from "../../forms/types";
import { useForm } from "../../forms/useForm";
import { useTranslations } from "../../i18n";
import { QrCode } from "../../QrCode";

const API = "/api/wireguard/";
const F = "configbuilder.";

/** What `get_server_info` answers. */
interface Info {
  status?: string;
  address?: string;
  peer_dns?: string;
  endpoint?: string;
  allowed_ips?: string;
  mtu?: string;
  pubkey?: string;
}

/** A Peers row the generator shows instead of a new peer (reference mode). */
export interface Reference {
  servers?: unknown;
  name?: unknown;
  pubkey?: unknown;
  privkey?: unknown;
  psk?: unknown;
  tunneladdress?: unknown;
  keepalive?: unknown;
}

/** The endpoint's `data()`: the instance's MTU and public key, and the endpoint and DNS
 * the instance had (`org-value`). */
interface Instance {
  mtu?: string;
  pubkey?: string;
  endpoint?: string;
  dns?: string;
  allowed?: string;
}

const text = (value: FieldValue | undefined) =>
  typeof value === "string"
    ? value
    : Array.isArray(value)
      ? value.join(",")
      : "";

/** `buildPeerConfig()`: the client's config from the fields. */
function config(values: Record<string, FieldValue>, instance: Instance) {
  const field = (name: string) => text(values[F + name]);
  const rows = ["[Interface]", `PrivateKey = ${field("privkey")}`];
  if (field("address")) rows.push(`Address = ${field("address")}`);
  if (field("peer_dns")) rows.push(`DNS = ${field("peer_dns")}`);
  if (instance.mtu) rows.push(`MTU = ${instance.mtu}`);
  rows.push("", "[Peer]", `PublicKey = ${instance.pubkey ?? "undefined"}`);
  if (field("psk")) rows.push(`PresharedKey = ${field("psk")}`);
  rows.push(`Endpoint = ${field("endpoint")}`);
  rows.push(`AllowedIPs = ${field("tunneladdress")}`);
  if (field("keepalive"))
    rows.push(`PersistentKeepalive = ${field("keepalive")}`);
  return rows.join("\n");
}

/** Save and Cancel, for the `configbuilder.actions` buttons row. */
const Actions = createContext<{ save: () => void; cancel: () => void }>({
  save: () => undefined,
  cancel: () => undefined,
});

/** The config, wide and tall. */
const output: FieldRenderer = function Output({ field, value, onChange }) {
  return (
    <Box sx={{ flexGrow: 1 }}>
      <Field
        field={{ ...field, height: "12" }}
        value={value}
        showHelp={false}
        onChange={(next) => onChange(field.id, next)}
      />
    </Box>
  );
};

/** `configbuilder.qrcode`: the config's QR code (the output's value, passed in), under the
 * row's label, which base_form draws whether there is a code or not. */
const qrcode: FieldRenderer = function QrRow({ field, value }) {
  const t = useTranslations();
  return (
    <Box>
      <Typography variant="caption" component="div" color="text.secondary">
        {field.label}
      </Typography>
      <QrCode text={text(value)} label={t("QR code")} />
    </Box>
  );
};

/** `configbuilder.actions` (type buttons, with cancel): Save and Cancel. */
const actions: FieldRenderer = function ActionButtons() {
  const t = useTranslations();
  const { save, cancel } = useContext(Actions);
  return (
    <ActionBar>
      <Button variant="contained" onClick={save}>
        {t("Save")}
      </Button>
      <Button variant="outlined" onClick={cancel}>
        {t("Cancel")}
      </Button>
    </ActionBar>
  );
};

/** The name, read-only while a stored peer is shown. */
const readonlyName: FieldRenderer = function Name({ field, value }) {
  return (
    <Field
      field={{ ...field, readonly: "true" }}
      value={value}
      showHelp={false}
      onChange={() => undefined}
    />
  );
};

const RENDERERS = {
  [`${F}output`]: output,
  [`${F}qrcode`]: qrcode,
  [`${F}actions`]: actions,
};

/** `configbuilder_set_reference_mode(true)`: these rows hidden. */
const REFERENCE_HIDDEN = [
  "servers",
  "endpoint",
  "peer_dns",
  "tunneladdress",
  "keepalive",
  "pubkey",
  "privkey",
  "psk",
  "address",
  "store_privkey",
  "actions",
].map((name) => F + name);

function Generator({
  form,
  shown,
  reference,
  onCancel,
}: {
  form: FormDefinition;
  shown: number;
  reference: Reference | null;
  onCancel: () => void;
}) {
  const [model, setModel] = useState<ModelData>();
  const [values, setValues] = useState<Record<string, FieldValue>>({});
  const [instance, setInstance] = useState<Instance>({});
  // The config as typed over, while the fields it came from are unchanged.
  const [edited, setEdited] = useState<{ from: string; text: string }>();
  const [errors, setErrors] = useState<Messages>({});
  const [failure, setFailure] = useState<string>();
  const [view, setView] = useState<View>({
    advanced: false,
    help: false,
    tab: 0,
  });
  // Whether a stored peer is shown (reference mode).
  const [referenced, setReferenced] = useState(false);
  /** `configbuilder_load_server()`: the instance's details, its address only when asked;
   * `true` once they are in. */
  const choose = useCallback(async (uuid: string, updateAddress = true) => {
    const info = await call<Info>(
      "GET",
      `${API}client/get_server_info/${uuid}`,
    );
    if (info.status !== "ok") return false;
    const allowed = info.allowed_ips || "0.0.0.0/0,::/0";
    setValues((current) => ({
      ...current,
      ...(updateAddress ? { [`${F}address`]: info.address ?? "" } : {}),
      [`${F}peer_dns`]: info.peer_dns ?? "",
      [`${F}endpoint`]: info.endpoint ?? "",
      [`${F}tunneladdress`]: allowed,
    }));
    setInstance({
      mtu: info.mtu,
      pubkey: info.pubkey,
      endpoint: info.endpoint,
      dns: info.peer_dns,
      allowed,
    });
    return true;
  }, []);

  /** `configbuilder_new()`. */
  const start = useCallback(
    () =>
      call<unknown>("GET", `${API}client/get_client_builder`)
        .then((answer) => {
          setFailure(undefined);
          setReferenced(false);
          const loaded = fromModel(answer, form);
          setModel(loaded);
          // "Private key storage is intentionally opt-in"
          setValues((current) => ({
            ...current,
            ...loaded.values,
            [`${F}store_privkey`]: false,
          }));
          // `$("#configbuilder\\.servers").val()`: null with no instance, sent as "null".
          const server = text(loaded.values[`${F}servers`]) || "null";
          choose(server).catch((thrown: unknown) =>
            setFailure(describe(thrown)),
          );
          // 26.7.11: a fresh PSK with each new peer (the generator's own button is gone).
          call<Record<string, string>>("GET", `${API}client/psk`)
            .then((generatedPsk) => {
              if (generatedPsk.status === "ok")
                setValues((current) => ({
                  ...current,
                  [`${F}psk`]: generatedPsk.psk ?? "",
                }));
            })
            .catch((thrown: unknown) => setFailure(describe(thrown)));
          return call<Record<string, string>>("GET", `${API}server/key_pair`);
        })
        .then((pair) => {
          setValues((current) => ({
            ...current,
            ...(pair.status === "ok"
              ? {
                  [`${F}pubkey`]: pair.pubkey ?? "",
                  [`${F}privkey`]: pair.privkey ?? "",
                }
              : {}),
          }));
          setErrors({});
        })
        .catch((thrown: unknown) => setFailure(describe(thrown))),
    [form, choose],
  );

  /** `configbuilder_load_reference()`: the stored peer, its instance's details but its
   * address, then reference mode. */
  const load = useCallback(
    (row: Reference) =>
      call<unknown>("GET", `${API}client/get_client_builder`)
        .then(async (answer) => {
          setFailure(undefined);
          const loaded = fromModel(answer, form);
          setModel(loaded);
          const plain = (value: unknown) =>
            typeof value === "string" ? value : "";
          const server = plain(row.servers);
          setValues((current) => ({
            ...current,
            ...loaded.values,
            [`${F}servers`]: server,
            [`${F}name`]: plain(row.name),
            [`${F}pubkey`]: plain(row.pubkey),
            [`${F}privkey`]: plain(row.privkey),
            [`${F}psk`]: plain(row.psk),
            [`${F}address`]: plain(row.tunneladdress),
            [`${F}keepalive`]: plain(row.keepalive),
          }));
          setErrors({});
          // The mode follows once the instance answered (a peer of none, or of two, never
          // gets there: upstream row B4).
          if (await choose(server, false)) setReferenced(true);
        })
        .catch((thrown: unknown) => setFailure(describe(thrown))),
    [form, choose],
  );

  // Each showing of the tab starts over, or shows the peer it was opened for.
  useEffect(() => {
    if (shown === 0) return;
    if (reference) void load(reference);
    else void start();
  }, [shown, start, load, reference]);

  const save = async () => {
    if (referenced) return;
    const field = (name: string) => text(values[F + name]);
    const server = field("servers");
    try {
      const answer = await call<{ validations?: Messages }>(
        "POST",
        `${API}client/add_client_builder`,
        {
          configbuilder: {
            enabled: "1",
            name: field("name"),
            pubkey: field("pubkey"),
            privkey:
              values[`${F}store_privkey`] === true ? field("privkey") : "",
            psk: field("psk"),
            tunneladdress: field("address"),
            keepalive: field("keepalive"),
            server,
            endpoint: field("endpoint"),
          },
        },
      );
      if (answer.validations) {
        // The peer's tunnel address is this form's address.
        const remapped = { ...answer.validations };
        const tunnel = remapped[`${F}tunneladdress`];
        if (tunnel !== undefined) {
          remapped[`${F}address`] = tunnel;
          delete remapped[`${F}tunneladdress`];
        }
        setErrors(remapped);
        return;
      }
      if (
        field("endpoint") !== (instance.endpoint ?? "") ||
        field("peer_dns") !== (instance.dns ?? "") ||
        field("tunneladdress") !== (instance.allowed ?? "")
      )
        await call<unknown>("POST", `${API}server/set_server/${server}`, {
          server: {
            endpoint: field("endpoint"),
            peer_dns: field("peer_dns"),
            allowed_ips: field("tunneladdress"),
          },
        });
      await start();
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    }
  };

  if (!model)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  const built = config(values, instance);
  const outputText = edited?.from === built ? edited.text : built;
  const shownValues = {
    ...values,
    [`${F}output`]: outputText,
    [`${F}qrcode`]: outputText,
  };
  const hidden: Shown = (field) =>
    !(
      referenced &&
      "id" in field &&
      REFERENCE_HIDDEN.includes(String(field.id))
    );
  return (
    <Actions.Provider value={{ save: () => void save(), cancel: onCancel }}>
      <Stack spacing={2}>
        {failure && <Alert severity="error">{failure}</Alert>}
        <FormBody
          form={form}
          model={{ ...model, values: shownValues }}
          errors={errors}
          view={view}
          onView={setView}
          shown={hidden}
          renderers={
            referenced
              ? { ...RENDERERS, [`${F}name`]: readonlyName }
              : RENDERERS
          }
          onChange={(id, value) => {
            if (id === `${F}output`) {
              setEdited({ from: built, text: text(value) });
              return;
            }
            setValues((current) => ({ ...current, [id]: value }));
            if (id === `${F}servers`)
              void choose(text(value)).catch((thrown: unknown) =>
                setFailure(describe(thrown)),
              );
          }}
        />
      </Stack>
    </Actions.Provider>
  );
}

/** The tab: `shown` counts its showings, each of which starts the generator over (or
 * shows `reference`, a stored peer opened from the Peers grid). */
export function PeerGenerator({
  shown,
  reference = null,
  onCancel = () => undefined,
}: {
  shown: number;
  reference?: Reference | null;
  onCancel?: () => void;
}) {
  const form = useForm("OPNsense", "Wireguard", "dialogConfigBuilder");
  if (form instanceof Error)
    return <Alert severity="error">{form.message}</Alert>;
  if (!form) return <LinearProgress />;
  return (
    <Generator
      form={form}
      shown={shown}
      reference={reference}
      onCancel={onCancel}
    />
  );
}
