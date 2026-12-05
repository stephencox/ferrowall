// views/OPNsense/IDS/policy.volt: Services: Intrusion Detection: Policy. The policies and the
// rule adjustments (`#rules`), each grid with its dialog; a policy's content as one multiple
// select per metadata property (the options' keys sorted, grouped by the part before the
// first dot), together posted as the comma-joined keys; Apply reconfigures IDS.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import { useEffect, useMemo, useState } from "react";
import type { FieldRenderer } from "../../forms/FormBody";
import type { FormDefinition, FormGrid } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";

const API = "/api/ids/settings/";
const TABS = ["#policies", "#rules"] as const;

interface ContentOption {
  value: string;
  label: string;
  selected: boolean;
}

/** The content field's options as `get_policy` gives them (the field is a hidden one in
 * the form: its options are read from the answer, as the volt reads its `data`). */
function contentOptions(data: unknown, id: string): ContentOption[] {
  let node: unknown = data;
  for (const part of id.split(".")) {
    if (node === null || typeof node !== "object") return [];
    node = (node as Record<string, unknown>)[part];
  }
  if (node === null || typeof node !== "object" || Array.isArray(node))
    return [];
  return Object.entries(
    node as Record<string, { value?: unknown; selected?: unknown }>,
  )
    .map(([key, option]) => ({
      value: key,
      label: typeof option.value === "string" ? option.value : key,
      selected: String(option.selected) === "1",
    }))
    .sort((a, b) => (a.value < b.value ? -1 : a.value > b.value ? 1 : 0));
}

/** The content field as the volt redraws it: a multiple select per property (the part of
 * each key before its first dot), the selection posted as the keys joined by commas. */
export const contentSelects: FieldRenderer = ({
  field,
  value,
  model,
  onChange,
}) => {
  const options = contentOptions(model.data, field.id);
  const chosen =
    typeof value === "string"
      ? value === ""
        ? []
        : value.split(",")
      : Array.isArray(value)
        ? value
        : options
            .filter((option) => option.selected)
            .map((option) => option.value);
  const sections: [string, ContentOption[]][] = [];
  for (const option of options) {
    const section = option.value.split(".")[0] ?? "";
    const last = sections[sections.length - 1];
    if (last && last[0] === section) last[1].push(option);
    else sections.push([section, [option]]);
  }
  return (
    <Stack spacing={1}>
      {sections.map(([section, items]) => (
        <Box key={section}>
          <Typography component="label" sx={{ fontWeight: 700 }}>
            {section}
          </Typography>
          <TextField
            select
            size="small"
            fullWidth
            value={chosen.filter((key) =>
              items.some((item) => item.value === key),
            )}
            slotProps={{
              select: { multiple: true, native: true },
              htmlInput: { "aria-label": section },
            }}
            onChange={(event) => {
              const select = event.target as unknown as HTMLSelectElement;
              const mine = [...select.selectedOptions].map(
                (option) => option.value,
              );
              const others = chosen.filter(
                (key) => !items.some((item) => item.value === key),
              );
              const all = options
                .map((option) => option.value)
                .filter((key) => mine.includes(key) || others.includes(key));
              onChange(field.id, all.join(","));
            }}
          >
            {items.map((item) => (
              <option key={item.value} value={item.value}>
                {item.label}
              </option>
            ))}
          </TextField>
        </Box>
      ))}
    </Stack>
  );
};

export function IdsPolicy() {
  const t = useTranslations();
  const policy = useForm("OPNsense", "IDS", "dialogPolicy");
  const policyGrid = useFormGrid(
    "OPNsense",
    "IDS",
    "dialogPolicy",
    "dialogPolicy",
  );
  const rule = useForm("OPNsense", "IDS", "dialogPolicyRule");
  const ruleGrid = useFormGrid(
    "OPNsense",
    "IDS",
    "dialogPolicyRule",
    "dialogPolicyRule",
  );
  const fromHash = () =>
    TABS.find((tab) => tab === window.location.hash) ?? "#policies";
  const [tab, setTab] = useState<string>(fromHash);
  const [applied, setApplied] = useState(0);
  const renderers = useMemo(() => ({ "policy.content": contentSelects }), []);
  useEffect(() => {
    const follow = () => setTab(fromHash());
    window.addEventListener("hashchange", follow);
    return () => window.removeEventListener("hashchange", follow);
  });
  const all = [policy, policyGrid, rule, ruleGrid];
  const failed = all.find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (all.some((found) => !found)) return <LinearProgress />;
  const endpoints = (kind: string) => ({
    search: `${API}search_${kind}`,
    get: `${API}get_${kind}/`,
    set: `${API}set_${kind}/`,
    add: `${API}add_${kind}/`,
    del: `${API}del_${kind}/`,
    toggle: `${API}toggle_${kind}/`,
  });
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="ids" refresh={applied} />
      </Stack>
      <Tabs
        value={tab}
        onChange={(_, value: string) => {
          setTab(value);
          window.history.pushState(null, "", value);
        }}
      >
        <Tab value="#policies" label={t("Policies")} />
        <Tab value="#rules" label={t("Rule adjustments")} />
      </Tabs>
      {tab === "#policies" && (
        <ModelGrid
          grid={policyGrid as FormGrid}
          dialog={policy as FormDefinition}
          title={t("Rule details")}
          endpoints={endpoints("policy")}
          apply="/api/ids/service/reconfigure"
          onApplied={() => setApplied((count) => count + 1)}
          renderers={renderers}
        />
      )}
      {tab === "#rules" && (
        <ModelGrid
          grid={ruleGrid as FormGrid}
          dialog={rule as FormDefinition}
          title={t("Rule details")}
          endpoints={endpoints("policy_rule")}
          apply="/api/ids/service/reconfigure"
          onApplied={() => setApplied((count) => count + 1)}
        />
      )}
    </Stack>
  );
}
