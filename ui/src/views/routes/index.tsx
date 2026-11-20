// views/OPNsense/Routes/index.volt: System: Routes: Configuration, the static routes grid
// over the dialogEditRoute form (several rows selected at once, each deleted by its own
// call), with Apply (`routes/routes/reconfigure`) and the view's note below the grid.
import Alert from "@mui/material/Alert";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/routes/routes/";

export function RoutesIndex() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Routes", "dialogEditRoute");
  const grid = useFormGrid(
    "OPNsense",
    "Routes",
    "dialogEditRoute",
    "dialogEditRoute",
  );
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
              title={t("Edit route")}
              apply={`${API}reconfigure`}
              endpoints={{
                search: `${API}searchroute/`,
                get: `${API}getroute/`,
                set: `${API}setroute/`,
                add: `${API}addroute/`,
                del: `${API}delroute/`,
                toggle: `${API}toggleroute/`,
              }}
            />
          )}
      <Typography variant="body2">
        {t(
          "Do not enter static routes for networks assigned on any interface of this firewall. Static routes are only used for networks reachable via a different router, and not reachable via your default gateway.",
        )}
      </Typography>
    </Stack>
  );
}
