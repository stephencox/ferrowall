// views/OPNsense/Auth/group.volt: System: Access: Groups, the groups grid over the
// `dialogGroup` form, without the clone command. (The view's `member_count` formatter is
// named by no column of the 26.7 grid, so the members show by name.)
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/auth/group/";

export function AuthGroup() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Auth", "dialogGroup");
  const grid = useFormGrid("OPNsense", "Auth", "dialogGroup", "dialogGroup");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  return (
    <Stack spacing={2}>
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
              title={t("Edit Group")}
              commands={() => ["edit", "delete"]}
              endpoints={{
                search: `${API}search/`,
                get: `${API}get/`,
                add: `${API}add/`,
                set: `${API}set/`,
                del: `${API}del/`,
              }}
            />
          )}
    </Stack>
  );
}
