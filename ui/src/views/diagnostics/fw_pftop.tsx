// views/OPNsense/Diagnostics/fw_pftop.volt: Firewall: Diagnostics: Sessions. pftop's
// sessions (`query_pf_top`), narrowed by a rule picked from `list_rule_ids` (the page's hash
// picks one at first), with the States page's formatters and the grid's own byte sizes.
import Stack from "@mui/material/Stack";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { column, stateFormatters, useRulePicker } from "./fw_states";

const API = "/api/diagnostics/firewall/";

function grid(t: (text: string) => string): FormGrid {
  const numeric = { type: "numeric" };
  return {
    edit_dialog_id: "",
    table_id: "grid-pftop",
    fields: [
      column("dir", t("Dir"), { width: "4em", formatter: "direction" }),
      column("proto", t("Proto"), { width: "6em" }),
      column("src", t("Source"), { formatter: "address", sortable: "false" }),
      column("gw", t("Gateway"), { formatter: "address", sortable: "false" }),
      column("dst", t("Destination"), {
        formatter: "address",
        sortable: "false",
      }),
      column("state", t("State")),
      column("age", t("Age (sec)"), numeric),
      column("expire", t("Expires (sec)"), numeric),
      column("pkts", t("Pkts"), numeric),
      column("bytes", t("Bytes"), { ...numeric, formatter: "bytes" }),
      column("avg", t("Avg"), { ...numeric, visible: "false" }),
      column("descr", t("Rule"), { formatter: "rule" }),
    ],
  };
}

export function DiagnosticsFwPftop() {
  const t = useTranslations();
  const { picker, requestHandler } = useRulePicker(t);
  return (
    <Stack spacing={2}>
      <ModelGrid
        grid={grid(t)}
        endpoints={{ search: `${API}query_pf_top`, get: "" }}
        select={false}
        formatters={stateFormatters(t)}
        requestHandler={requestHandler}
        actions={picker}
      />
    </Stack>
  );
}
