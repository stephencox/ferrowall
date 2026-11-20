// views/OPNsense/Interface/settings.volt: Interfaces: Settings, the dialogSettings form with
// Apply (saving it first, then `interfaces/settings/reconfigure`), and under the DUID field
// the links that fill it with the configured one or a new LLT, LL, UUID or EN DUID (the
// `duids` the get answered), or clear it.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { Field } from "../../forms/Field";
import type { FieldRenderer } from "../../forms/FormBody";
import { ModelForm } from "../../forms/ModelForm";
import { useForm } from "../../forms/useForm";
import { useTranslations } from "../../i18n";

const API = "/api/interfaces/settings/";

const LINKS = [
  ["current", "Insert the currently configured DUID"],
  ["llt", "Insert a new LLT DUID"],
  ["ll", "Insert a new LL DUID"],
  ["uuid", "Insert a new UUID DUID"],
  ["en", "Insert a new EN DUID"],
] as const;

function DuidLinks({ props }: { props: Parameters<FieldRenderer>[0] }) {
  const t = useTranslations();
  const { field, value, model, error, onChange } = props;
  const data = (model.data ?? {}) as { duids?: Record<string, unknown> };
  const duid = (id: string) =>
    typeof data.duids?.[id] === "string" ? data.duids[id] : "";
  return (
    <Stack spacing={0.5}>
      <Field
        field={field}
        value={value}
        error={error}
        showHelp={false}
        onChange={(changed) => onChange(field.id, changed)}
      />
      {LINKS.map(([id, label]) => (
        <Link
          key={id}
          component="button"
          type="button"
          sx={{ alignSelf: "flex-start" }}
          onClick={() => onChange(field.id, duid(id))}
        >
          {t(label)}
        </Link>
      ))}
      <Link
        component="button"
        type="button"
        color="error"
        sx={{ alignSelf: "flex-start" }}
        onClick={() => onChange(field.id, "")}
      >
        <Typography variant="caption">{t("Clear")}</Typography>
      </Link>
    </Stack>
  );
}

const renderers: Record<string, FieldRenderer> = {
  "settings.dhcp6_duid": (props) => <DuidLinks props={props} />,
};

export function InterfaceSettings() {
  const form = useForm("OPNsense", "Interfaces", "dialogSettings");
  if (!form) return <LinearProgress />;
  if (form instanceof Error)
    return <Alert severity="error">{form.message}</Alert>;
  return (
    <ModelForm
      form={form}
      get={`${API}get`}
      set={`${API}set`}
      apply={`${API}reconfigure`}
      renderers={renderers}
    />
  );
}
