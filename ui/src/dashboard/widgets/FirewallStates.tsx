// www/js/widgets/FirewallStates.js: the firewall's states in use of their limit, every
// minute.
import { parseInteger } from "../format";
import { GaugeWidget } from "../GaugeWidget";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";

function FirewallStatesWidget({ translations, tick }: WidgetProps) {
  const found = useWidgetData<{ current?: unknown; limit?: unknown }>(
    "/api/diagnostics/firewall/pf_states",
    tick,
  );
  let data: number[] = [];
  if (found) {
    const current = parseInteger(found.current);
    const limit = parseInteger(found.limit);
    data = [current, limit - current];
  }
  const [first = 0, second = 0] = data;
  return (
    <GaugeWidget
      label={translations.title ?? "Firewall States"}
      data={data}
      labels={[translations.used ?? "", translations.free ?? ""]}
      secondary={data.length > 0 && `(${first} / ${first + second})`}
    />
  );
}

export const FirewallStates: WidgetType = {
  component: FirewallStatesWidget,
  tickTimeout: 60,
  minW: 1,
};
