// www/js/widgets/InterfaceStatistics.js: each interface's counters, every tick. From 700 px
// wide a table (bytes as `_formatBytes()`, counts as `toLocaleString()`), narrower a
// doughnut of each interface's packets in and out, its legend from 451 px. Stock upserts
// the table's rows by interface and never drops one; here the table is each answer's.
import Link from "@mui/material/Link";
import { CLASSIC_TEN } from "../../charts/TimeChart";
import { PieChart } from "../../charts/PieChart";
import { decodeEntities } from "../../html";
import { formatBytes, parseInteger } from "../format";
import { TableWidget } from "../TableWidget";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";

type Counters = Record<string, unknown>;

const count = (value: unknown) => parseInteger(value).toLocaleString();

function InterfaceStatisticsWidget({ translations, tick, width }: WidgetProps) {
  const data = useWidgetData<{ interfaces?: Record<string, Counters> }>(
    "/api/diagnostics/traffic/interface",
    tick,
  );
  if (!data) return null;
  const interfaces = Object.entries(data.interfaces ?? {});
  const name = (counters: Counters) =>
    typeof counters.name === "string" ? decodeEntities(counters.name) : "";
  if (width < 700)
    return (
      <PieChart
        title={translations.title ?? "Interface Statistics"}
        slices={interfaces.map(([, counters], index) => ({
          label: name(counters),
          value:
            parseInteger(counters["packets received"]) +
            parseInteger(counters["packets transmitted"]),
          color: CLASSIC_TEN[index % CLASSIC_TEN.length],
        }))}
        format={(value) => value.toLocaleString()}
        empty=""
        legendLimit={width > 450 ? undefined : 0}
        percentages={false}
      />
    );
  return (
    <TableWidget
      header={{
        interface: translations.interface,
        bytesin: translations.bytesin,
        bytesout: translations.bytesout,
        packetsin: translations.packetsin,
        packetsout: translations.packetsout,
        errorsin: translations.errorsin,
        errorsout: translations.errorsout,
        collisions: translations.collisions,
      }}
      rows={interfaces.map(([id, counters]) => ({
        // The answer's own key for the interface, unique in it.
        key: id,
        cells: {
          interface: (
            <Link href={`/interfaces.php?if=${encodeURIComponent(id)}`}>
              {name(counters)}
            </Link>
          ),
          bytesin: formatBytes(parseInteger(counters["bytes received"])) || "0",
          bytesout:
            formatBytes(parseInteger(counters["bytes transmitted"])) || "0",
          packetsin: count(counters["packets received"]),
          packetsout: count(counters["packets transmitted"]),
          errorsin: count(counters["input errors"]),
          errorsout: count(counters["output errors"]),
          collisions: count(counters.collisions),
        },
      }))}
    />
  );
}

export const InterfaceStatistics: WidgetType = {
  component: InterfaceStatisticsWidget,
};
