// general.volt's Peer generator tab (dialogConfigBuilder). Each time the tab is shown it
// starts over (`configbuilder_new()`): a new peer's defaults (`client/get_client_builder`,
// whose instance choice, set as setFormData() sets it, fetches that instance's details), a
// fresh key pair (`server/key_pair`), and allowed IPs `0.0.0.0/0,::/0`. Choosing an
// instance fills the address, DNS and endpoint from `client/get_server_info`. The client
// config is rebuilt from the fields on every change, line by line as
// `configbuilder_update_config()` builds it, with its QR code. Store and generate next posts
// the peer (`client/add_client_builder`, the address as its tunnel address, whose error is
// shown on the address), saves the instance's endpoint and DNS when they were changed
// (`server/set_server`), and starts over.
import CheckIcon from "@mui/icons-material/Check";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Tooltip from "@mui/material/Tooltip";
import Typography from "@mui/material/Typography";
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useState,
} from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { Field } from "../../forms/Field";
import {
  FormBody,
  type FieldRenderer,
  type Messages,
  type View,
} from "../../forms/FormBody";
import { fromModel, type ModelData } from "../../forms/model";
import type { FieldValue, FormDefinition } from "../../forms/types";
import { useForm } from "../../forms/useForm";
import { useTranslations } from "../../i18n";
import { QrCode } from "../../QrCode";
import { generated } from "./keys";

const API = "/api/wireguard/";
const F = "configbuilder.";

/** What `get_server_info` answers. */
interface Info {
  status?: string;
  address?: string;
  peer_dns?: string;
  endpoint?: string;
  mtu?: string;
  pubkey?: string;
}

/** The endpoint's `data()`: the instance's MTU and public key, and the endpoint and DNS
 * the instance had (`org-value`). */
interface Instance {
  mtu?: string;
  pubkey?: string;
  endpoint?: string;
  dns?: string;
}

const text = (value: FieldValue | undefined) =>
  typeof value === "string"
    ? value
    : Array.isArray(value)
      ? value.join(",")
      : "";

/** `configbuilder_update_config()`: the client's config from the fields. */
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

/** Store and generate next, for the button that takes the info row's place. */
const Store = createContext<() => void>(() => undefined);

const psk = generated("Generate new psk.", `${API}client/psk`, [
  [`${F}psk`, "psk"],
]);

/** The config, wide and tall, with its QR code. */
const output: FieldRenderer = function Output({ field, value, onChange }) {
  const t = useTranslations();
  return (
    <Stack direction="row" spacing={2} sx={{ alignItems: "flex-start" }}>
      <Box sx={{ flexGrow: 1 }}>
        <Field
          field={{ ...field, height: "12" }}
          value={value}
          showHelp={false}
          onChange={(next) => onChange(field.id, next)}
        />
      </Box>
      <QrCode text={text(value)} label={t("QR code")} />
    </Stack>
  );
};

/** The save button btn_configbuilder_save, in the store_btn row under its label. */
const store: FieldRenderer = function StoreButton({ field }) {
  const save = useContext(Store);
  const label = field.label ?? "";
  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
      <Typography variant="body2">{label}</Typography>
      <Tooltip title={label}>
        <IconButton color="primary" aria-label={label} onClick={save}>
          <CheckIcon />
        </IconButton>
      </Tooltip>
    </Stack>
  );
};

const RENDERERS = {
  [`${F}psk`]: psk,
  [`${F}output`]: output,
  [`${F}store_btn`]: store,
};

function Generator({ form, shown }: { form: FormDefinition; shown: number }) {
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
  /** The instance's details (its `change` handler). */
  const choose = useCallback(async (uuid: string) => {
    const info = await call<Info>(
      "GET",
      `${API}client/get_server_info/${uuid}`,
    );
    if (info.status !== "ok") return;
    setValues((current) => ({
      ...current,
      [`${F}address`]: info.address ?? "",
      [`${F}peer_dns`]: info.peer_dns ?? "",
      [`${F}endpoint`]: info.endpoint ?? "",
    }));
    setInstance({
      mtu: info.mtu,
      pubkey: info.pubkey,
      endpoint: info.endpoint,
      dns: info.peer_dns,
    });
  }, []);

  /** `configbuilder_new()`. */
  const start = useCallback(
    () =>
      call<unknown>("GET", `${API}client/get_client_builder`)
        .then((answer) => {
          setFailure(undefined);
          const loaded = fromModel(answer, form);
          setModel(loaded);
          setValues((current) => ({ ...current, ...loaded.values }));
          const server = text(loaded.values[`${F}servers`]);
          choose(server).catch((thrown: unknown) =>
            setFailure(describe(thrown)),
          );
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
            [`${F}tunneladdress`]: "0.0.0.0/0,::/0",
          }));
          setErrors({});
        })
        .catch((thrown: unknown) => setFailure(describe(thrown))),
    [form, choose],
  );

  // Each showing of the tab starts over.
  useEffect(() => {
    if (shown > 0) void start();
  }, [shown, start]);

  const save = async () => {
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
        field("peer_dns") !== (instance.dns ?? "")
      )
        await call<unknown>("POST", `${API}server/set_server/${server}`, {
          server: { endpoint: field("endpoint"), peer_dns: field("peer_dns") },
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
  const shownValues = {
    ...values,
    [`${F}output`]: edited?.from === built ? edited.text : built,
  };
  return (
    <Store.Provider value={() => void save()}>
      <Stack spacing={2}>
        {failure && <Alert severity="error">{failure}</Alert>}
        <FormBody
          form={form}
          model={{ ...model, values: shownValues }}
          errors={errors}
          view={view}
          onView={setView}
          renderers={RENDERERS}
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
    </Store.Provider>
  );
}

/** The tab: `shown` counts its showings, each of which starts the generator over. */
export function PeerGenerator({ shown }: { shown: number }) {
  const form = useForm("OPNsense", "Wireguard", "dialogConfigBuilder");
  if (form instanceof Error)
    return <Alert severity="error">{form.message}</Alert>;
  if (!form) return <LinearProgress />;
  return <Generator form={form} shown={shown} />;
}
