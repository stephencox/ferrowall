// www/services_ntpd_gps.php: Services: Network Time: GPS, over
// /ferrowall/www/services_ntpd_gps.php. The GPS type (choosing one loads its defaults, as
// the stock page's set_gps_default() does), the serial port and baud rate (the port only
// when the system has serial ports), the NMEA sentences (posted as their sum, `nmea`), the
// fudge times, stratum, flags (prefer and do-not-use exclude each other), clock ID, and
// behind "Advanced" the init commands with the NMEA checksum calculator.
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import FormControlLabel from "@mui/material/FormControlLabel";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import NativeSelect from "@mui/material/NativeSelect";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableFooter from "@mui/material/TableFooter";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import { useState } from "react";
import { useTranslations } from "../i18n";
import {
  Advanced,
  FormHead,
  Messages,
  Row,
  SaveRow,
  useLegacyPage,
} from "./legacy_page";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_FOOT,
  STACKED_ROW,
  STACKED_TABLE,
} from "../table/stack";

const PAGE = "/ferrowall/www/services_ntpd_gps.php";

type Text = string | null;

interface Data {
  pconfig: Record<string, Text>;
  serialports: string[];
}

const FLAGS = [
  "prefer",
  "noselect",
  "flag1",
  "flag2",
  "flag3",
  "flag4",
  "subsec",
] as const;
type Flag = (typeof FLAGS)[number];

interface Values {
  type: string;
  port: string;
  speed: string;
  nmea: string;
  fudge1: string;
  fudge2: string;
  stratum: string;
  refid: string;
  initcmd: string;
  nmeastring: string;
  flags: Record<Flag, boolean>;
}

/** `$pconfig[...]`'s `!empty()`. */
const filled = (value: Text | undefined) =>
  value !== null && value !== undefined && value !== "" && value !== "0";

/** The types in the page's order, with each one's title. */
const TYPES: [string, string, string][] = [
  ["Generic", "Generic", "Generic"],
  ["Default", "Default", ""],
  ["Garmin", "Garmin", "$PGRM... Most Garmin"],
  [
    "MediaTek",
    "MediaTek",
    "$PMTK... Adafruit, Fastrax, some Garmin and others",
  ],
  ["SiRF", "SiRF", "$PSRF... Used by many devices"],
  ["U-Blox", "U-Blox", "$PUBX... U-Blox 5, 6 and probably 7"],
  ["SureGPS", "SureGPS", "$PMTK... Sure Electronics SKG16B"],
  ["Custom", "Custom", ""],
];

const SPEEDS: [string, string][] = [
  ["0", "4800"],
  ["16", "9600"],
  ["32", "19200"],
  ["48", "38400"],
  ["64", "57600"],
  ["80", "115200"],
];

const SENTENCES: [number, string][] = [
  [0, "All"],
  [1, "RMC"],
  [2, "GGA"],
  [4, "GLL"],
  [8, "ZDA or ZDG"],
];

/** set_gps_default()'s values per type: NMEA, speed, fudge times and init commands. */
const DEFAULTS: Record<
  string,
  { nmea: string; speed: string; fudge1: string; fudge2: string; init: string }
> = {
  Default: {
    nmea: "0",
    speed: "0",
    fudge1: "0.155",
    fudge2: "",
    init: "JFBVQlgsNDAsR1NWLDAsMCwwLDAqNTkNCiRQVUJYLDQwLEdMTCwwLDAsMCwwKjVDDQokUFVCWCw0MCxaREEsMCwwLDAsMCo0NA0KJFBVQlgsNDAsVlRHLDAsMCwwLDAqNUUNCiRQVUJYLDQwLEdTViwwLDAsMCwwKjU5DQokUFVCWCw0MCxHU0EsMCwwLDAsMCo0RQ0KJFBVQlgsNDAsR0dBLDAsMCwwLDANCiRQVUJYLDQwLFRYVCwwLDAsMCwwDQokUFVCWCw0MCxSTUMsMCwwLDAsMCo0Ng0KJFBVQlgsNDEsMSwwMDA3LDAwMDMsNDgwMCwwDQokUFVCWCw0MCxaREEsMSwxLDEsMQ0K",
  },
  Garmin: {
    nmea: "0",
    speed: "0",
    fudge1: "",
    fudge2: "0.600",
    init: "JFBHUk1DLCwsLCwsLCwsLDMsLDIsOCo1RQ0KJFBHUk1DMSwsMSwsLCwsLFcsLCwsLCwsKjMwDQokUEdSTU8sLDMqNzQNCiRQR1JNTyxHUFJNQywxKjNEDQokUEdSTU8sR1BHR0EsMSoyMA0KJFBHUk1PLEdQR0xMLDEqMjYNCg==",
  },
  Generic: { nmea: "0", speed: "0", fudge1: "", fudge2: "0.400", init: "" },
  MediaTek: {
    nmea: "0",
    speed: "0",
    fudge1: "",
    fudge2: "0.400",
    init: "JFBNVEsyMjUsMCoyQg0KJFBNVEszMTQsMSwxLDAsMSwwLDAsMCwwLDAsMCwwLDAsMCwwLDAsMCwwLDEsMCoyOA0KJFBNVEszMDEsMioyRQ0KJFBNVEszMjAsMCoyRg0KJFBNVEszMzAsMCoyRQ0KJFBNVEszODYsMCoyMw0KJFBNVEszOTcsMCoyMw0KJFBNVEsyNTEsNDgwMCoxNA0K",
  },
  SiRF: {
    nmea: "0",
    speed: "0",
    fudge1: "",
    fudge2: "0.704",
    init: "JFBTUkYxMDMsMDAsMDAsMDEsMDEqMjUNCiRQU1JGMTAzLDAxLDAwLDAxLDAxKjI0DQokUFNSRjEwMywwMiwwMCwwMCwwMSoyNA0KJFBTUkYxMDMsMDMsMDAsMDAsMDEqMjQNCiRQU1JGMTAzLDA0LDAwLDAxLDAxKjI0DQokUFNSRjEwMywwNSwwMCwwMCwwMSoyNA0KJFBTUkYxMDAsMSw0ODAwLDgsMSwwKjBFDQo=",
  },
  "U-Blox": {
    nmea: "0",
    speed: "0",
    fudge1: "",
    fudge2: "0.400",
    init: "JFBVQlgsNDAsR0dBLDEsMSwxLDEsMCwwKjVBDQokUFVCWCw0MCxHTEwsMSwxLDEsMSwwLDAqNUMNCiRQVUJYLDQwLEdTQSwwLDAsMCwwLDAsMCo0RQ0KJFBVQlgsNDAsR1NWLDAsMCwwLDAsMCwwKjU5DQokUFVCWCw0MCxSTUMsMSwxLDEsMSwwLDAqNDcNCiRQVUJYLDQwLFZURywwLDAsMCwwLDAsMCo1RQ0KJFBVQlgsNDAsR1JTLDAsMCwwLDAsMCwwKjVEDQokUFVCWCw0MCxHU1QsMCwwLDAsMCwwLDAqNUINCiRQVUJYLDQwLFpEQSwxLDEsMSwxLDAsMCo0NA0KJFBVQlgsNDAsR0JTLDAsMCwwLDAsMCwwKjREDQokUFVCWCw0MCxEVE0sMCwwLDAsMCwwLDAqNDYNCiRQVUJYLDQwLEdQUSwwLDAsMCwwLDAsMCo1RA0KJFBVQlgsNDAsVFhULDAsMCwwLDAsMCwwKjQzDQokUFVCWCw0MCxUSFMsMCwwLDAsMCwwLDAqNTQNCiRQVUJYLDQxLDEsMDAwNywwMDAzLDQ4MDAsMCoxMw0K",
  },
  SureGPS: {
    nmea: "1",
    speed: "16",
    fudge1: "",
    fudge2: "0.407",
    init: "JFBNVEsyMjUsMCoyQg0KJFBNVEszMTQsMSwxLDAsMSwwLDUsMCwwLDAsMCwwLDAsMCwwLDAsMCwwLDEsMCoyRA0KJFBNVEszMDEsMioyRQ0KJFBNVEszOTcsMCoyMw0KJFBNVEsxMDIqMzENCiRQTVRLMzEzLDEqMkUNCiRQTVRLNTEzLDEqMjgNCiRQTVRLMzE5LDAqMjUNCiRQTVRLNTI3LDAuMDAqMDANCiRQTVRLMjUxLDk2MDAqMTcNCg==",
  },
};

function values(data: Data): Values {
  const p = data.pconfig;
  const text = (name: string) => p[name] ?? "";
  const type = text("type");
  const speed = text("speed");
  return {
    type: TYPES.some(([value]) => value === type) ? type : "Generic",
    port: data.serialports.includes(text("port")) ? text("port") : "",
    speed: SPEEDS.some(([value]) => value === speed) ? speed : "0",
    nmea: text("nmea"),
    fudge1: text("fudge1"),
    fudge2: text("fudge2"),
    stratum: text("stratum"),
    refid: text("refid"),
    initcmd: text("initcmd"),
    nmeastring: "",
    flags: Object.fromEntries(
      FLAGS.map((flag) => [
        flag,
        flag === "prefer" ? !filled(p.prefer) : filled(p[flag]),
      ]),
    ) as Record<Flag, boolean>,
  };
}

/** The NMEA sentences the select shows for a stored sum. */
function sentences(nmea: string): number[] {
  const sum = Number.parseInt(nmea, 10) || 0;
  return SENTENCES.map(([bit]) => bit).filter((bit) =>
    bit === 0 ? !filled(nmea) : (sum & bit) !== 0,
  );
}

/** The form as the stock page posts it. */
export function form(current: Values, ports: boolean): Record<string, unknown> {
  const body: Record<string, unknown> = { type: current.type };
  if (ports) body.port = current.port;
  body.speed = current.speed;
  body.nmea = current.nmea;
  body.fudge1 = current.fudge1;
  body.fudge2 = current.fudge2;
  body.stratum = current.stratum;
  for (const flag of FLAGS) if (current.flags[flag]) body[flag] = "on";
  body.refid = current.refid;
  body.initcmd = current.initcmd;
  body.nmeastring = current.nmeastring;
  body.Submit = "Save";
  return body;
}

/** The checksum calculator's XOR of a command's characters, as two hex digits. */
function checksum(command: string): string {
  let sum = 0;
  for (const char of command) sum ^= char.charCodeAt(0);
  return sum.toString(16).toUpperCase().padStart(2, "0");
}

export function ServicesNtpdGps() {
  const t = useTranslations();
  const { data, current, setCurrent, reads, busy, answer, failure, save } =
    useLegacyPage<Data, Values>(PAGE, values);
  const [showHelp, setShowHelp] = useState(false);
  const [sum, setSum] = useState<string>();
  if (!data || !current)
    return (
      <Stack spacing={2}>
        <Messages failure={failure} />
        {!failure && <LinearProgress />}
      </Stack>
    );
  const set = (change: Partial<Values>) =>
    setCurrent({ ...current, ...change });
  const chooseType = (type: string) => {
    const defaults = DEFAULTS[type];
    if (!defaults) {
      set({ type });
      return;
    }
    set({
      type,
      nmea: defaults.nmea,
      speed: defaults.speed,
      fudge1: defaults.fudge1,
      fudge2: defaults.fudge2,
      stratum: "",
      refid: "",
      initcmd: atob(defaults.init),
      flags: {
        ...current.flags,
        flag1: true,
        flag2: false,
        flag3: true,
        flag4: false,
        subsec: false,
      },
    });
  };
  const text = (
    name: "fudge1" | "fudge2" | "stratum" | "refid" | "nmeastring",
    label: string,
  ) => (
    <TextField
      size="small"
      value={current[name]}
      slotProps={{ htmlInput: { "aria-label": label } }}
      onChange={(event) => set({ [name]: event.target.value })}
    />
  );
  const flag = (name: Flag, label: string) => (
    <Box key={name}>
      <FormControlLabel
        label={label}
        control={
          <Checkbox
            checked={current.flags[name]}
            onChange={(event) => {
              const on = event.target.checked;
              const flags = { ...current.flags, [name]: on };
              // Prefer and do-not-use exclude each other.
              if (name === "prefer") flags.noselect = !on;
              if (name === "noselect") flags.prefer = !on;
              set({ flags });
            }}
          />
        }
      />
    </Box>
  );
  const ports = data.serialports.length > 0;
  return (
    <Stack spacing={2} key={reads}>
      <Messages answer={answer} failure={failure} />
      <Paper variant="outlined">
        <Table sx={STACKED_TABLE} size="small">
          <FormHead
            title={t("NTP Serial GPS Configuration")}
            showHelp={showHelp}
            onShowHelp={setShowHelp}
          />
          <TableBody sx={STACKED_BODY}>
            <Row
              title={t("GPS")}
              showHelp={showHelp}
              help={
                <>
                  {t(
                    "This option allows you to select a predefined configuration.",
                  )}
                  <br />
                  <strong>{t("Note:")}</strong>{" "}
                  {t("Select Generic if your GPS is not listed.")}
                  <br />
                  <strong>{t("Note:")}</strong>{" "}
                  {t(
                    "The predefined configurations assume your GPS has already been set to NMEA mode.",
                  )}
                </>
              }
            >
              <NativeSelect
                value={current.type}
                inputProps={{ "aria-label": t("GPS") }}
                onChange={(event) => chooseType(event.target.value)}
              >
                {TYPES.map(([value, label, title]) => (
                  <option key={value} value={value} title={title || undefined}>
                    {value === "MediaTek" ? label : t(label)}
                  </option>
                ))}
              </NativeSelect>
            </Row>
            {ports && (
              <Row
                title={t("Serial port")}
                showHelp={showHelp}
                help={
                  <>
                    {t(
                      "All serial ports are listed, be sure to pick the port with the GPS attached.",
                    )}
                    <br />
                    {t(
                      "Note: A higher baud rate is generally only helpful if the GPS is sending too many sentences. It is recommended to configure the GPS to send only one sentence at a baud rate of 4800 or 9600.",
                    )}
                  </>
                }
              >
                <NativeSelect
                  value={current.port}
                  inputProps={{ "aria-label": t("Serial port") }}
                  onChange={(event) => set({ port: event.target.value })}
                >
                  <option value="">{t("none")}</option>
                  {data.serialports.map((port) => (
                    <option key={port} value={port}>
                      {port}
                    </option>
                  ))}
                </NativeSelect>
                <Typography variant="body2">
                  {t("Serial port baud rate.")}
                </Typography>
                <NativeSelect
                  value={current.speed}
                  inputProps={{ "aria-label": "speed" }}
                  onChange={(event) => set({ speed: event.target.value })}
                >
                  {SPEEDS.map(([value, label]) => (
                    <option key={value} value={value}>
                      {label}
                    </option>
                  ))}
                </NativeSelect>
              </Row>
            )}
            <Row
              title={t("NMEA sentences")}
              showHelp={showHelp}
              help={t(
                "By default NTP will listen for all supported NMEA sentences. Here one or more sentences to listen for may be specified.",
              )}
            >
              <TextField
                select
                size="small"
                value={sentences(current.nmea).map(String)}
                slotProps={{
                  select: { multiple: true, native: true },
                  htmlInput: { "aria-label": t("NMEA sentences") },
                }}
                onChange={(event) => {
                  const chosen = Array.from(
                    (event.target as unknown as HTMLSelectElement)
                      .selectedOptions,
                    (option) => Number.parseInt(option.value, 10),
                  );
                  set({ nmea: String(chosen.reduce((a, b) => a + b, 0)) });
                }}
              >
                {SENTENCES.map(([bit, label]) => (
                  <option key={bit} value={bit}>
                    {t(label)}
                  </option>
                ))}
              </TextField>
            </Row>
            <Row
              title={t("Fudge time 1 (seconds)")}
              showHelp={showHelp}
              help={t(
                "Fudge time 1 is used to specify the GPS PPS signal offset (default: 0.0).",
              )}
            >
              {text("fudge1", "Fudge time 1")}
            </Row>
            <Row
              title={t("Fudge time 2 (seconds)")}
              showHelp={showHelp}
              help={t(
                "Fudge time 2 is used to specify the GPS time offset (default: 0.0).",
              )}
            >
              {text("fudge2", "Fudge time 2")}
            </Row>
            <Row
              title={t("Stratum")}
              showHelp={showHelp}
              help={
                <>
                  {t("(0-16)")}
                  <br />
                  {t(
                    "This may be used to change the GPS Clock stratum (default: 0). This may be useful if, for some reason, you want ntpd to prefer a different clock",
                  )}
                </>
              }
            >
              {text("stratum", "Stratum")}
            </Row>
            <Row title={t("Flags")} showHelp={false}>
              <Typography variant="body2">
                {t(
                  "Normally there should be no need to change these options from the defaults.",
                )}
              </Typography>
              {flag(
                "prefer",
                t("NTP should prefer this clock (default: enabled)."),
              )}
              {flag(
                "noselect",
                t(
                  "NTP should not use this clock, it will be displayed for reference only (default: disabled).",
                ),
              )}
              {flag(
                "flag1",
                t("Enable PPS signal processing (default: enabled)."),
              )}
              {flag(
                "flag2",
                t(
                  "Enable falling edge PPS signal processing (default: rising edge).",
                ),
              )}
              {flag(
                "flag3",
                t("Enable kernel PPS clock discipline (default: enabled)."),
              )}
              {flag(
                "flag4",
                t("Obscure location in timestamp (default: unobscured)."),
              )}
              {flag(
                "subsec",
                t(
                  "Log the sub-second fraction of the received time stamp (default: Not logged).",
                ),
              )}
            </Row>
            <Row
              title={t("Clock ID")}
              showHelp={showHelp}
              help={
                <>
                  {t("(1 to 4 characters)")}
                  <br />
                  {t(
                    "This may be used to change the GPS Clock ID (default: GPS).",
                  )}
                </>
              }
            >
              {text("refid", "Reference ID")}
            </Row>
            <Row title={t("GPS Initialization")} showHelp={false}>
              <Advanced caption={t("Show GPS Initialization commands")}>
                <TextField
                  multiline
                  minRows={7}
                  fullWidth
                  value={current.initcmd}
                  slotProps={{
                    htmlInput: { "aria-label": "GPS initialization" },
                  }}
                  onChange={(event) => set({ initcmd: event.target.value })}
                />
                <Typography variant="body2">
                  {t(
                    "Note: Commands entered here will be sent to the GPS during initialization. Please read and understand your GPS documentation before making any changes here.",
                  )}
                </Typography>
                <Typography component="strong" sx={{ fontWeight: 600 }}>
                  {t("NMEA checksum calculator")}
                </Typography>
                <Typography variant="body2">
                  {t(
                    'Enter the text between "$" and "*" of a NMEA command string.',
                  )}
                </Typography>
                <Stack direction="row" spacing={1}>
                  {text("nmeastring", "NMEA command")}
                  <Button
                    variant="contained"
                    onClick={() => setSum(checksum(current.nmeastring))}
                  >
                    {t("Calculate")}
                  </Button>
                </Stack>
                <Typography variant="body2">
                  {t("Checksum:")}{" "}
                  {sum ?? t('Please click the "Calculate" to get a result.')}
                </Typography>
              </Advanced>
            </Row>
            <SaveRow
              busy={busy}
              onSave={() => void save(form(current, ports))}
            />
          </TableBody>
          <TableFooter sx={STACKED_FOOT}>
            <TableRow sx={STACKED_ROW}>
              <TableCell sx={STACKED_CELL} colSpan={2}>
                {t(
                  "A GPS connected via a serial port may be used as a reference clock for NTP. If the GPS also supports PPS and is properly configured, and connected, that GPS may also be used as a Pulse Per Second clock reference. NOTE: a USB GPS may work, but is not recommended due to USB bus timing issues.",
                )}
                <br />
                <br />
                {t(
                  "For the best results, NTP should have at least three sources of time. So it is best to configure at least 2 servers under %sServices: Network Time%s to minimize clock drift if the GPS data is not valid over time. Otherwise ntpd may only use values from the unsynchronized local clock when providing time to clients.",
                )
                  .split("%s")
                  .map((part, index) =>
                    index === 1 ? (
                      // The one link among the parts.
                      <Link key="link" href="/services_ntpd.php">
                        {part}
                      </Link>
                    ) : (
                      part
                    ),
                  )}
              </TableCell>
            </TableRow>
          </TableFooter>
        </Table>
      </Paper>
    </Stack>
  );
}
