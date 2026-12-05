// views/OPNsense/Ntpd/status.volt: Services: Network Time: Status. Once `ntpd/service/meta`
// answers, the peers grid over `ntpd/service/status` (no paging, no selection), each
// heading with its help from meta, the status shown by its name (its description on hover)
// and the connection type with its meaning; then, when `ntpd/service/gps` reports a fix,
// the GPS panel (position with a map link, altitude, satellites).
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tooltip from "@mui/material/Tooltip";
import Typography from "@mui/material/Typography";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { call } from "../../api";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row } from "../../grid/search";
import { useTranslations } from "../../i18n";

interface Meta {
  key?: Record<string, string>;
  symbols?: {
    status?: Record<string, { descr?: string; status?: string }>;
    connection_type?: Record<string, string>;
  };
}

interface Gps {
  ok?: unknown;
  lat?: number;
  lat_deg?: number;
  lat_min?: number;
  lat_dir?: string;
  lon?: number;
  lon_deg?: number;
  lon_min?: number;
  lon_dir?: string;
  alt?: string;
  alt_unit?: string;
  sat?: string;
  gps_satview?: string;
}

/** The view's columns in its order, none sortable. */
const COLUMNS: [string, string][] = [
  ["status", "Status"],
  ["server", "Server"],
  ["refid", "Ref ID"],
  ["stratum", "Stratum"],
  ["type", "Type"],
  ["when", "When"],
  ["poll", "Poll"],
  ["reach", "Reach"],
  ["delay", "Delay"],
  ["offset", "Offset"],
  ["jitter", "Jitter"],
];

function peersGrid(t: (text: string) => string, meta: Meta): FormGrid {
  return {
    edit_dialog_id: "",
    table_id: "ntpd-table",
    fields: COLUMNS.map(([id, label]) => ({
      "column-id": id,
      label: t(label),
      type: "string",
      visible: "true",
      sortable: "false",
      identifier: "false",
      formatter: id === "status" || id === "type" ? id : undefined,
      help: meta.key?.[id],
    })),
  };
}

/** A value with its meaning on hover, or the value alone. */
function helped(value: ReactNode, help: string | undefined) {
  return help ? (
    <Tooltip title={help}>
      <span>{value}</span>
    </Tooltip>
  ) : (
    value
  );
}

/** The view's GPS texts, which it leaves untranslated. */
function GpsPanel({ gps }: { gps: Gps }) {
  const items: ReactNode[] = [];
  if (gps.lat !== undefined && gps.lon !== undefined) {
    items.push(
      <Box key="lat">
        <strong>Latitude:</strong> {gps.lat.toFixed(5)} ({gps.lat_deg}&deg;{" "}
        {((gps.lat_min ?? 0) * 60).toFixed(5)}
        {gps.lat_dir})
      </Box>,
      <Box key="lon">
        <strong>Longitude:</strong> {gps.lon.toFixed(5)} ({gps.lon_deg}&deg;{" "}
        {((gps.lon_min ?? 0) * 60).toFixed(5)}
        {gps.lon_dir})
      </Box>,
      <Box key="map">
        <Link
          target="_gmaps"
          href={`https://maps.google.com/?q=${gps.lat},${gps.lon}`}
        >
          View on Google Maps
        </Link>
      </Box>,
    );
  }
  if (gps.alt !== undefined) {
    items.push(
      <Box key="alt">
        <strong>Altitude:</strong> {gps.alt} {gps.alt_unit ?? ""}
      </Box>,
    );
  }
  if (gps.sat !== undefined || gps.gps_satview !== undefined) {
    const parts = [
      gps.gps_satview ? `in view ${gps.gps_satview}` : "",
      gps.gps_satview && gps.sat ? ", " : "",
      gps.sat ? `in use ${gps.sat}` : "",
    ];
    items.push(
      <Box key="sat">
        <strong>Satellites:</strong> {parts.join(" ")}
      </Box>,
    );
  }
  return (
    <Box>
      <Typography variant="h6" component="h4">
        GPS Information
      </Typography>
      {items.length > 0 ? (
        items
      ) : (
        <Typography>No valid GPS fields available.</Typography>
      )}
    </Box>
  );
}

export function NtpdStatus() {
  const t = useTranslations();
  const [meta, setMeta] = useState<Meta>();
  const [gps, setGps] = useState<Gps>();
  useEffect(() => {
    call<Meta>("GET", "/api/ntpd/service/meta").then(setMeta, () => undefined);
    call<{ gps?: Gps }>("GET", "/api/ntpd/service/gps").then(
      (answer) => setGps(answer.gps ?? {}),
      () => undefined,
    );
  }, []);
  const grid = useMemo(
    () => (meta ? peersGrid(t, meta) : undefined),
    [t, meta],
  );
  const formatters = useMemo(
    () => ({
      status: (row: Row) => {
        const symbol = meta?.symbols?.status?.[shownValue(row, "status")];
        return helped(symbol?.status, symbol?.descr);
      },
      type: (row: Row) =>
        helped(
          shownValue(row, "type"),
          meta?.symbols?.connection_type?.[shownValue(row, "type")],
        ),
    }),
    [meta],
  );
  return (
    <Paper variant="outlined" sx={{ p: 1.25 }}>
      <Stack spacing={2}>
        {grid && (
          <ModelGrid
            grid={grid}
            select={false}
            formatters={formatters}
            endpoints={{ search: "/api/ntpd/service/status", get: "" }}
          />
        )}
        {gps?.ok ? <GpsPanel gps={gps} /> : null}
      </Stack>
    </Paper>
  );
}
