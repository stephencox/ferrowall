// views/OPNsense/Diagnostics/ndp.volt: Interfaces: Diagnostics: NDP Table, each device's
// IPv6 neighbors (`search_ndp`), with Refresh.
import RefreshIcon from "@mui/icons-material/Refresh";
import Button from "@mui/material/Button";
import Stack from "@mui/material/Stack";
import { useState } from "react";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { neighborGrid } from "./arp";

const API = "/api/diagnostics/interface/";

export function DiagnosticsNdp() {
  const t = useTranslations();
  const [reload, setReload] = useState(0);
  return (
    <Stack spacing={2}>
      <ModelGrid
        grid={neighborGrid(t, t("IPv6"), false)}
        select={false}
        reload={reload}
        endpoints={{ search: `${API}search_ndp/`, get: "" }}
      />
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <Button
          variant="outlined"
          endIcon={<RefreshIcon />}
          onClick={() => setReload((count) => count + 1)}
        >
          {t("Refresh")}
        </Button>
      </Stack>
    </Stack>
  );
}
