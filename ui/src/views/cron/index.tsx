// views/OPNsense/Cron/index.volt: the jobs grid over Cron's dialogEdit form, with Apply
// (`cron/service/reconfigure`). Cron/ItemController's `/ui/cron/item/open/<uuid>` opens that
// job's dialog as the page's openDialog() does.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { useLocation } from "../../navigation";

const ITEM = "/ui/cron/item/open/";

export function CronIndex() {
  const t = useTranslations();
  const { pathname } = useLocation();
  const dialog = useForm("OPNsense", "Cron", "dialogEdit");
  const grid = useFormGrid("OPNsense", "Cron", "dialogEdit", "dialogEdit");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  const open = pathname.startsWith(ITEM)
    ? pathname.slice(ITEM.length)
    : undefined;
  return (
    <Stack spacing={2}>
      <Tabs value={0}>
        <Tab label={t("Jobs")} />
      </Tabs>
      {failed instanceof Error && (
        <Alert severity="error">{failed.message}</Alert>
      )}
      {!dialog || !grid
        ? !failed && <LinearProgress />
        : !(dialog instanceof Error) &&
          !(grid instanceof Error) && (
            <ModelGrid
              grid={grid}
              dialog={dialog}
              title={t("Edit job")}
              open={open}
              apply="/api/cron/service/reconfigure"
              endpoints={{
                search: "/api/cron/settings/search_jobs",
                get: "/api/cron/settings/get_job/",
                set: "/api/cron/settings/set_job/",
                add: "/api/cron/settings/add_job/",
                del: "/api/cron/settings/del_job/",
                toggle: "/api/cron/settings/toggle_job/",
              }}
            />
          )}
    </Stack>
  );
}
