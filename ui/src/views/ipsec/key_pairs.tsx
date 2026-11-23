// views/OPNsense/IPsec/key_pairs.volt: VPN: IPsec: Key Pairs, the pairs grid over
// dialogKeyPair, with Apply (`ipsec/service/reconfigure`) and the service widget. Beside
// the key type, the stock page's size picker (the type's sizes, 2048 for RSA and 384 for
// ECDSA when the type changes) and its generate button, which fills both keys from
// `key_pairs/gen_key_pair`.
import SettingsIcon from "@mui/icons-material/Settings";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import Tooltip from "@mui/material/Tooltip";
import { useEffect, useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { Field } from "../../forms/Field";
import type { FieldRenderer } from "../../forms/FormBody";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { ServiceControl } from "../../service/ServiceControl";
import { useTranslations } from "../../i18n";
import { chosen } from "../trust/shared";

const API = "/api/ipsec/key_pairs/";

/** The size picker's options, by key type, and the size a type change selects. */
const SIZES: Record<string, { sizes: [string, string][]; start: string }> = {
  rsa: {
    sizes: ["1024", "2048", "3072", "4096", "8192"].map((size) => [size, size]),
    start: "2048",
  },
  ecdsa: {
    sizes: [
      ["256", "NIST P-256"],
      ["384", "NIST P-384"],
      ["521", "NIST P-521"],
    ],
    start: "384",
  },
};

interface Generated {
  status?: string;
  pubkey?: string;
  privkey?: string;
}

/** The key type, with the size picker and the generate button beside it. */
const keyType: FieldRenderer = function KeyType({
  field,
  value,
  model,
  error,
  onChange,
}) {
  const t = useTranslations();
  const kind = chosen(value);
  const [size, setSize] = useState(SIZES[kind]?.start ?? "");
  const [failure, setFailure] = useState<string>();
  useEffect(() => setSize(SIZES[kind]?.start ?? ""), [kind]);
  const generate = async () => {
    setFailure(undefined);
    try {
      const answer = await call<Generated>(
        "GET",
        `${API}gen_key_pair/${kind}/${size}`,
      );
      if (answer.status === "ok") {
        onChange("keyPair.publicKey", answer.pubkey ?? "");
        onChange("keyPair.privateKey", answer.privkey ?? "");
      }
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    }
  };
  const title = t("Generate new.");
  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: "flex-start" }}>
      <Box sx={{ flexGrow: 1 }}>
        <Field
          field={field}
          value={value}
          options={model.options[field.id]}
          error={error}
          showHelp={false}
          onChange={(next) => onChange(field.id, next)}
        />
        {failure && <Alert severity="error">{failure}</Alert>}
      </Box>
      <TextField
        select
        size="small"
        value={size}
        sx={{ width: 140 }}
        slotProps={{
          select: { native: true },
          htmlInput: { "aria-label": t("Key size") },
        }}
        onChange={(event) => setSize(event.target.value)}
      >
        {(SIZES[kind]?.sizes ?? []).map(([option, label]) => (
          <option key={option} value={option}>
            {label}
          </option>
        ))}
      </TextField>
      <Tooltip title={title}>
        <IconButton aria-label={title} onClick={() => void generate()}>
          <SettingsIcon />
        </IconButton>
      </Tooltip>
    </Stack>
  );
};

export function IpsecKeyPairs() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "IPsec", "dialogKeyPair");
  const grid = useFormGrid(
    "OPNsense",
    "IPsec",
    "dialogKeyPair",
    "dialogKeyPair",
  );
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="ipsec" />
      </Stack>
      <ModelGrid
        grid={grid}
        dialog={dialog}
        title={t("Edit key pair")}
        renderers={{ "keyPair.keyType": keyType }}
        endpoints={{
          search: `${API}search_item/`,
          get: `${API}get_item/`,
          add: `${API}add_item/`,
          set: `${API}set_item/`,
          del: `${API}del_item/`,
        }}
        apply="/api/ipsec/service/reconfigure"
      />
    </Stack>
  );
}
