// www/js/widgets/Swap.js: swap used and free in whole MB (each device's kilobytes added
// up, then rounded down, free never below 0), every minute, each slice's tooltip in MB
// (26.7.11); a box without swap shows what the stock gauge prints for 0 of 0.
import { parseInteger } from "../format";
import { GaugeWidget } from "../GaugeWidget";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";

function SwapWidget({ translations, tick }: WidgetProps) {
  const found = useWidgetData<{ swap: Array<Record<string, unknown>> }>(
    "/api/diagnostics/system/system_swap",
    tick,
  );
  let data: number[] = [];
  if (found) {
    let total = 0;
    let used = 0;
    for (const device of found.swap) {
      total += parseInteger(device.total);
      used += parseInteger(device.used);
    }
    const totalMb = Math.floor(total / 1024);
    const usedMb = Math.floor(used / 1024);
    data = [usedMb, Math.max(0, totalMb - usedMb)];
  }
  const [first = 0, second = 0] = data;
  return (
    <GaugeWidget
      label={translations.title ?? "Swap"}
      data={data}
      labels={[translations.used ?? "", translations.free ?? ""]}
      secondary={data.length > 0 && `${first} / ${first + second} MB`}
      tooltip={(label, value) => `${label}: ${value} MB`}
    />
  );
}

export const Swap: WidgetType = {
  component: SwapWidget,
  tickTimeout: 60,
  minW: 1,
};
