// www/js/widgets/Mbuf.js: the mbuf clusters in use of the limit, every minute.
import { parseInteger } from "../format";
import { GaugeWidget } from "../GaugeWidget";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";

function MbufWidget({ translations, tick }: WidgetProps) {
  const found = useWidgetData<{ "mbuf-statistics": Record<string, unknown> }>(
    "/api/diagnostics/system/system_mbuf",
    tick,
  );
  let data: number[] = [];
  if (found) {
    const current = parseInteger(found["mbuf-statistics"]["cluster-total"]);
    const limit = parseInteger(found["mbuf-statistics"]["cluster-max"]);
    data = [current, limit - current];
  }
  const [first = 0, second = 0] = data;
  return (
    <GaugeWidget
      label={translations.title ?? "Mbuf"}
      data={data}
      labels={[translations.used ?? "", translations.free ?? ""]}
      secondary={data.length > 0 && `(${first} / ${first + second})`}
    />
  );
}

export const Mbuf: WidgetType = {
  component: MbufWidget,
  tickTimeout: 60,
  minW: 1,
};
