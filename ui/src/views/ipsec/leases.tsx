// views/OPNsense/IPsec/leases.volt: VPN: IPsec: Lease Status. The pools
// (`ipsec/leases/pools`) as the Pool filter's options, then the leases grid
// (`leases/search`, filtered by the pools chosen), each lease's online state an icon.
import SyncAltIcon from "@mui/icons-material/SyncAlt";
import LinearProgress from "@mui/material/LinearProgress";
import TextField from "@mui/material/TextField";
import { useEffect, useState } from "react";
import { call } from "../../api";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { gridOf } from "./grid";

export function IpsecLeases() {
  const t = useTranslations();
  const [pools, setPools] = useState<string[]>();
  const [chosen, setChosen] = useState<string[]>([]);
  const [reload, setReload] = useState(0);
  useEffect(() => {
    call<{ pools?: Record<string, unknown> | unknown[] }>(
      "GET",
      "/api/ipsec/leases/pools",
    ).then(
      (answer) =>
        setPools(
          answer.pools && !Array.isArray(answer.pools)
            ? Object.keys(answer.pools)
            : [],
        ),
      () => setPools([]),
    );
  }, []);
  // The grid is built once the pools are known, as the volt builds it in their callback.
  if (!pools) return <LinearProgress />;
  const filter = (
    <TextField
      select
      size="small"
      label={t("Pool")}
      value={chosen}
      sx={{ minWidth: 200 }}
      slotProps={{
        select: { multiple: true, native: true },
        inputLabel: { shrink: true },
      }}
      onChange={(event) => {
        const select = event.target as unknown as HTMLSelectElement;
        setChosen([...select.selectedOptions].map((option) => option.value));
        setReload((count) => count + 1);
      }}
    >
      {pools.map((pool) => (
        <option key={pool} value={pool}>
          {pool}
        </option>
      ))}
    </TextField>
  );
  return (
    <ModelGrid
      grid={gridOf("grid-leases", [
        ["online", t("Online"), { formatter: "online" }],
        ["address", t("Address"), { identifier: "true" }],
        ["pool", t("Pool"), { identifier: "true" }],
        ["user", t("User")],
      ])}
      select={false}
      actions={filter}
      reload={reload}
      requestHandler={(request) =>
        chosen.length > 0 ? { ...request, pool: chosen } : { ...request }
      }
      formatters={{
        online: (row: Row) => (
          <SyncAltIcon
            fontSize="small"
            color={row.online === true ? "success" : "error"}
          />
        ),
      }}
      endpoints={{ search: "/api/ipsec/leases/search", get: "" }}
    />
  );
}
