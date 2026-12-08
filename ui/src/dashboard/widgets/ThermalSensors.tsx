// www/js/widgets/ThermalSensors.js: a bar per chosen sensor (all by default), green under
// 70 °C, amber from 70, red from 80, its length the temperature on 0–100, every tick. Stock
// labels the clamped value (105 °C reads 100°C) and, once it has said there are no
// sensors, never draws any; here a sensor reads its own temperature and sensors that
// appear later are drawn.
import InfoOutlinedIcon from "@mui/icons-material/InfoOutlined";
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import Stack from "@mui/material/Stack";
import { decodeEntities } from "../../html";
import {
  useWidgetData,
  withDefaults,
  type WidgetOption,
  type WidgetProps,
  type WidgetType,
} from "../Widget";

const PATH = "/api/diagnostics/system/system_temperature";

type Sensor = Record<string, unknown>;

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

const sensorsOf = (answer: unknown): Sensor[] =>
  Array.isArray(answer) ? (answer as Sensor[]) : [];
const labelOf = (sensor: Sensor) =>
  `${text(sensor.type_translated)} ${text(sensor.device_seq)}`;

function options(
  translations: Record<string, string>,
  answer?: unknown,
): Record<string, WidgetOption> {
  const sensors = sensorsOf(answer);
  return {
    sensors: {
      title: translations.title,
      type: "select_multiple",
      options: sensors.map((sensor) => ({
        value: text(sensor.device),
        label: labelOf(sensor),
      })),
      default: sensors.map((sensor) => text(sensor.device)),
    },
  };
}

function ThermalSensorsWidget({ config, translations, tick }: WidgetProps) {
  const data = useWidgetData<unknown>(PATH, tick);
  if (data === undefined) return null;
  const sensors = sensorsOf(data);
  if (sensors.length === 0)
    return (
      <Box sx={{ textAlign: "center", my: 4 }}>
        <Link href="/system_advanced_misc.php">
          {translations.unconfigured}
        </Link>
      </Box>
    );
  const chosen = withDefaults(config, options(translations, data)).sensors;
  const shown = Array.isArray(chosen) ? chosen.map(String) : [];
  return (
    <Stack spacing={1} sx={{ mx: 1 }}>
      <Box sx={{ textAlign: "right" }}>
        <InfoOutlinedIcon
          fontSize="small"
          aria-label={translations.help}
          titleAccess={translations.help}
        />
      </Box>
      {sensors
        .filter((sensor) => shown.includes(text(sensor.device)))
        .map((sensor) => {
          const celsius = Number.parseFloat(text(sensor.temperature));
          const fahrenheit = ((celsius * 9) / 5 + 32).toFixed(1);
          const length = Math.max(1, Math.min(100, celsius));
          const level = celsius >= 80 ? "hot" : celsius >= 70 ? "warm" : "ok";
          const label = labelOf(sensor);
          return (
            <Stack
              key={text(sensor.device)}
              direction="row"
              spacing={1}
              sx={{ alignItems: "center" }}
            >
              <Box sx={{ width: 80, flexShrink: 0, fontSize: "0.8rem" }}>
                {label}
              </Box>
              <Box
                role="meter"
                aria-label={label}
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={length}
                data-level={level}
                title={`${text(sensor.device)}: ${text(sensor.temperature)}°C / ${fahrenheit}°F`}
                sx={{
                  flexGrow: 1,
                  height: 22,
                  borderRadius: 11,
                  bgcolor: "#E5E5E5",
                  overflow: "hidden",
                }}
              >
                <Box
                  sx={{
                    width: `${length}%`,
                    height: "100%",
                    borderRadius: 11,
                    display: "flex",
                    alignItems: "center",
                    pl: 1,
                    color: "#ffffff",
                    fontSize: 12,
                    fontWeight: 600,
                    bgcolor:
                      level === "hot"
                        ? "#dc3545"
                        : level === "warm"
                          ? "#ffc107"
                          : "#28a745",
                  }}
                >
                  {`${celsius}°C`}
                </Box>
              </Box>
            </Stack>
          );
        })}
    </Stack>
  );
}

export const ThermalSensors: WidgetType = {
  component: ThermalSensorsWidget,
  options,
  optionsFrom: PATH,
};
