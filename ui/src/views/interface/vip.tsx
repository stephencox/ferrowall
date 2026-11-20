// views/OPNsense/Interface/vip.volt: Virtual IPs: Settings, the VIP grid over the dialogVip
// form with Apply (`interfaces/vip_settings/reconfigure`):
// - a type filter beside the search, posted as `mode`;
// - `modeFormatter`: a column shows only for the modes its grid field names, a boolean one
//   as a check or a cross;
// - the dialog shows the rows of the chosen mode (`.mode_<mode>`), and a CARP VIP's VHID
//   has "Select an unassigned VHID" (`get_unused_vhid`) beside it;
// - `#search=<phrase>` searches for it at first.
import CheckIcon from "@mui/icons-material/Check";
import CloseIcon from "@mui/icons-material/Close";
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import FormControl from "@mui/material/FormControl";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Stack from "@mui/material/Stack";
import { useState, type ChangeEvent } from "react";
import { call } from "../../api";
import { Field } from "../../forms/Field";
import type { FieldRenderer } from "../../forms/FormBody";
import type { FormGrid, GridColumn } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { byAction } from "../trust/shared";

const API = "/api/interfaces/vip_settings/";

const shown = byAction("vip.mode", "mode");

/** `modeFormatter`, given the grid's own fields (which carry each column's `mode`). */
export function modeFormatter(grid: FormGrid) {
  return (row: Row, column: GridColumn) => {
    const field = grid.fields.find(
      (found) => found["column-id"] === column["column-id"],
    );
    const value = row[column["column-id"]];
    const modes = (field?.mode ?? "").split(/\s+/);
    if (!modes.includes(typeof row.mode === "string" ? row.mode : ""))
      return "";
    if (field?.type === "boolean" && (value === "0" || value === "1"))
      return value === "1" ? (
        <CheckIcon fontSize="small" data-value={value} />
      ) : (
        <CloseIcon fontSize="small" data-value={value} />
      );
    return typeof value === "string" || typeof value === "number"
      ? String(value)
      : "";
  };
}

/** The VHID with its button for a CARP VIP. */
function VhidField({ props }: { props: Parameters<FieldRenderer>[0] }) {
  const t = useTranslations();
  const { field, value, model, error, onChange } = props;
  const mode = model.values["vip.mode"];
  const carp = Array.isArray(mode) && mode[0] === "carp";
  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: "flex-start" }}>
      <Field
        field={field}
        value={value}
        error={error}
        showHelp={false}
        onChange={(changed) => onChange(field.id, changed)}
      />
      {carp && (
        <Button
          variant="outlined"
          sx={{ flexShrink: 0 }}
          onClick={() =>
            void call<{ vhid?: number }>("GET", `${API}get_unused_vhid`).then(
              (found) => {
                if (found.vhid !== undefined)
                  onChange(field.id, String(found.vhid));
              },
            )
          }
        >
          {t("Select an unassigned VHID")}
        </Button>
      )}
    </Stack>
  );
}

const renderers: Record<string, FieldRenderer> = {
  "vip.vhid": (props) => <VhidField props={props} />,
};

/** `getUrlHash('search')`: the phrase after `search=`, past a tab name before `&`. */
function searchHash(tab: string) {
  const action = tab.includes("&") ? tab.slice(tab.indexOf("&") + 1) : tab;
  return action.startsWith("search=")
    ? decodeURIComponent(action.slice("search=".length))
    : "";
}

export function InterfaceVip({ tab }: { tab: string }) {
  const t = useTranslations();
  const [modes, setModes] = useState<string[]>([]);
  const dialog = useForm("OPNsense", "Interfaces", "dialogVip");
  const grid = useFormGrid("OPNsense", "Interfaces", "dialogVip", "dialogVip");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  const filter = (
    <FormControl size="small" sx={{ minWidth: 200 }}>
      <InputLabel shrink htmlFor="mode_filter">
        {t("Filter type")}
      </InputLabel>
      <NativeSelect
        value={modes}
        onChange={(event: ChangeEvent<HTMLSelectElement>) =>
          setModes(
            [...event.target.selectedOptions].map((option) => option.value),
          )
        }
        input={<OutlinedInput label={t("Filter type")} notched />}
        inputProps={{ id: "mode_filter", multiple: true }}
      >
        <option value="ipalias">{t("IP Alias")}</option>
        <option value="carp">{t("CARP")}</option>
        <option value="proxyarp">{t("Proxy ARP")}</option>
      </NativeSelect>
    </FormControl>
  );
  return (
    <ModelGrid
      key={modes.join(",")}
      grid={grid}
      dialog={dialog}
      title={t("Edit Virtual IP")}
      apply={`${API}reconfigure`}
      shown={shown}
      renderers={renderers}
      initialPhrase={searchHash(tab)}
      actions={filter}
      requestHandler={(request) =>
        modes.length > 0 ? { ...request, mode: modes } : { ...request }
      }
      formatters={{ modeFormatter: modeFormatter(grid) }}
      endpoints={{
        search: `${API}search_item/`,
        get: `${API}get_item/`,
        set: `${API}set_item/`,
        add: `${API}add_item/`,
        del: `${API}del_item/`,
      }}
    />
  );
}
