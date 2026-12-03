// views/OPNsense/Interface/assignment.volt (26.7.10): Interfaces: Assignments, the
// assignments grid over the dialogAssignment form, with Apply
// (`interfaces/assignment/reconfigure`). Its `statusformatter` draws the row's `icon`
// classes, the device's plug in its state's colour; `ipv4typeformatter` and
// `ipv6typeformatter` show a static address, else the type. In the dialog, the IPv4 and IPv6
// types show their own fields (`.type4_<type>`, `.type6_<type>`) and the hardware settings
// show while "Overwrite global settings" is on. As the page's `settings-changed` handler,
// `interfaces/assignment/pending` is asked after each search, and a pending change shows
// the apply button's change message.
import { useCallback, useEffect, useState } from "react";
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import PowerIcon from "@mui/icons-material/Power";
import { call } from "../../api";
import type { Shown } from "../../forms/FormBody";
import { useForm, useFormGrid } from "../../forms/useForm";
import type { GridColumn } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { plugColour } from "../routing/configuration";
import { chosen } from "../trust/shared";

const API = "/api/interfaces/assignment/";

const formatters = {
  statusformatter: (row: Row, column: GridColumn) => {
    const classes = shownValue(row, column["column-id"]);
    return classes.includes("fa-plug") ? (
      <PowerIcon fontSize="small" color={plugColour(classes)} />
    ) : null;
  },
  ipv4typeformatter: (row: Row) =>
    row.type4 === "staticv4"
      ? shownValue(row, "ipaddr")
      : shownValue(row, "type4"),
  ipv6typeformatter: (row: Row) =>
    row.type6 === "staticv6"
      ? shownValue(row, "ipaddrv6")
      : shownValue(row, "type6"),
};

/** `select.ipoption`'s change handler and `#interface.hw_settings_overwrite`'s: a `type4`
 * or `type6` row shows for its own type only, a `hw_settings_overwrite` row while the
 * overwrite is on. */
export const byType: Shown = (field, values) => {
  const classes = typeof field.style === "string" ? field.style.split(" ") : [];
  for (const family of ["type4", "type6"]) {
    if (
      classes.includes(family) &&
      !classes.includes(`${family}_${chosen(values[`interface.${family}`])}`)
    )
      return false;
  }
  if (classes.includes("hw_settings_overwrite"))
    return values["interface.hw_settings_overwrite"] === true;
  return true;
};

export function InterfaceAssignment() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Interfaces", "dialogAssignment");
  const grid = useFormGrid(
    "OPNsense",
    "Interfaces",
    "dialogAssignment",
    "dialogAssignment",
  );
  const [pending, setPending] = useState(false);
  const check = useCallback(() => {
    call<{ status?: string }>("GET", `${API}pending`)
      .then((answer) => setPending(answer.status === "pending"))
      .catch(() => setPending(false));
  }, []);
  useEffect(check, [check]);
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  return (
    <Stack spacing={2}>
      {pending && (
        <Alert severity="info">
          {t(
            "The interface configuration has been changed. Apply the pending changes in order for them to take effect.",
          )}
        </Alert>
      )}
      <ModelGrid
        grid={grid}
        dialog={dialog}
        title={t("Edit Assignment")}
        apply={`${API}reconfigure`}
        formatters={formatters}
        shown={byType}
        onResult={check}
        endpoints={{
          search: `${API}search_item/`,
          get: `${API}get_item/`,
          set: `${API}set_item/`,
          add: `${API}add_item/`,
          del: `${API}del_item/`,
        }}
      />
    </Stack>
  );
}
