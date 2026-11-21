// views/OPNsense/Firewall/group.volt: Firewall: Groups, the group grid over the groupEdit
// form with Apply (`firewall/group/reconfigure`): `ifname` links to the group's rules, and
// the system's own groups (a uuid without dashes) have no commands.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";

const API = "/api/firewall/group/";

export function FirewallGroup() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Firewall", "groupEdit");
  const grid = useFormGrid("OPNsense", "Firewall", "groupEdit", "groupEdit");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  const stored = (row: Row) =>
    typeof row.uuid === "string" && row.uuid.includes("-");
  return (
    <ModelGrid
      grid={grid}
      dialog={dialog}
      title={t("Edit Group")}
      apply={`${API}reconfigure`}
      commands={(row) => (stored(row) ? ["edit", "copy", "delete"] : [])}
      formatters={{
        ifname: (row: Row) => {
          const name = typeof row.ifname === "string" ? row.ifname : "";
          return (
            <Link
              href={`/ui/firewall/filter/#interface=${encodeURIComponent(name)}`}
            >
              {name}
            </Link>
          );
        },
      }}
      endpoints={{
        search: `${API}search_item`,
        get: `${API}get_item/`,
        set: `${API}set_item/`,
        add: `${API}add_item/`,
        del: `${API}del_item/`,
      }}
    />
  );
}
