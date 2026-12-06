// www/js/widgets/Memory.js: memory used (less the ZFS ARC), the ARC and free, in MB, every
// minute; the share used and "used / total MB" under the gauge.
import { parseInteger } from "../format";
import { GaugeWidget } from "../GaugeWidget";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";

interface Resources {
  memory: Record<string, unknown>;
}

function MemoryWidget({ translations, tick }: WidgetProps) {
  const found = useWidgetData<Resources>(
    "/api/diagnostics/system/system_resources",
    tick,
  );
  const memory = found?.memory;
  let data: number[] = [];
  if (memory && memory.total !== undefined) {
    const used = parseInteger(memory.used_frmt);
    const arc = "arc" in memory ? parseInteger(memory.arc_frmt) : 0;
    const total = parseInteger(memory.total_frmt);
    data = [used - arc, arc, total - used];
  }
  const [first = 0, second = 0, third = 0] = data;
  const sum = first + second + third;
  return (
    <GaugeWidget
      label={translations.title ?? "Memory"}
      data={data}
      labels={[
        translations.used ?? "",
        translations.arc ?? "",
        translations.free ?? "",
      ]}
      colors={["#D94F00", "#A8C49B", "#E5E5E5"]}
      tooltip={(label, value) => `${label}: ${value} MB`}
      primary={`${((first / sum) * 100).toFixed(2)}%`}
      secondary={data.length > 0 && `${first} / ${sum} MB`}
    />
  );
}

export const Memory: WidgetType = {
  component: MemoryWidget,
  tickTimeout: 60,
  minW: 1,
};
