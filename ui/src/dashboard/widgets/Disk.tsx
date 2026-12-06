// www/js/widgets/Disk.js: every five minutes, the root file system's gauge (its used share,
// "used / total" in powers of 1000) or, three columns wide or more, a bar per mount of
// used and free space against the largest one, each named `mount [type]`.
import Box from "@mui/material/Box";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { formatBytes, formatField } from "../format";
import { GaugeWidget } from "../GaugeWidget";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";

interface Device {
  mountpoint: string;
  type: string;
  used_bytes: number;
  total_bytes: number;
  used_pct: number;
}

function DiskWidget({ translations, tick, w }: WidgetProps) {
  const found = useWidgetData<{ devices?: Device[] }>(
    "/api/diagnostics/system/system_disk",
    tick,
  );
  const devices = found?.devices ?? [];
  const used = translations.used ?? "";
  const free = translations.free ?? "";
  if (w >= 3) {
    const widest = Math.max(...devices.map((device) => device.total_bytes), 0);
    return (
      <Stack spacing={1}>
        {devices.map((device) => {
          const share = (bytes: number) =>
            widest > 0 ? (bytes / widest) * 100 : 0;
          const spare = device.total_bytes - device.used_bytes;
          return (
            <Stack
              key={device.mountpoint}
              direction="row"
              spacing={1}
              sx={{ alignItems: "center" }}
            >
              <Typography
                variant="body2"
                sx={{ minWidth: 80, textAlign: "right" }}
              >
                {device.mountpoint}
              </Typography>
              <Box
                role="img"
                aria-label={`${device.mountpoint} [${device.type}]`}
                sx={{ display: "flex", flexGrow: 1, height: 16 }}
              >
                <Box
                  title={`${used}: ${formatBytes(device.used_bytes)}`}
                  sx={{
                    width: `${share(device.used_bytes)}%`,
                    bgcolor: "#D94F00",
                  }}
                />
                <Box
                  title={`${free}: ${formatBytes(spare)}`}
                  sx={{ width: `${share(spare)}%`, bgcolor: "#E5E5E5" }}
                />
              </Box>
            </Stack>
          );
        })}
      </Stack>
    );
  }
  const root = devices.find((device) => device.mountpoint === "/");
  if (!root)
    return (
      <GaugeWidget label={translations.title ?? "Disk"} data={[]} labels={[]} />
    );
  const pct = [root.used_pct, 100 - root.used_pct];
  const spare = root.total_bytes - root.used_bytes;
  return (
    <GaugeWidget
      label={translations.title ?? "Disk"}
      data={[root.used_bytes, spare]}
      labels={[used, free]}
      tooltip={(label, value) =>
        `${label}: ${pct[value === root.used_bytes ? 0 : 1]}%`
      }
      primary={`${root.used_pct}%`}
      secondary={`${formatField(root.used_bytes, 1)} / ${formatField(root.total_bytes, 1)}`}
    />
  );
}

export const Disk: WidgetType = {
  component: DiskWidget,
  tickTimeout: 300,
  minW: 1,
};
