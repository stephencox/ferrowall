// www/services_ntpd_pps.php: Services: Network Time: PPS, over
// /ferrowall/www/services_ntpd_pps.php: the serial port (only when the system has serial
// ports), fudge time, stratum, three flags and the clock ID, posted as the stock form does.
import Box from "@mui/material/Box";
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
import { useState } from "react";
import { useTranslations } from "../i18n";
import { FormHead, Messages, Row, SaveRow, useLegacyPage } from "./legacy_page";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_FOOT,
  STACKED_ROW,
  STACKED_TABLE,
} from "../table/stack";

const PAGE = "/ferrowall/www/services_ntpd_pps.php";

type Text = string | null;

interface Data {
  pconfig: Record<string, Text>;
  serialports: string[];
}

const FLAGS = ["flag2", "flag3", "flag4"] as const;
type Flag = (typeof FLAGS)[number];

interface Values {
  port: string;
  fudge1: string;
  stratum: string;
  refid: string;
  flags: Record<Flag, boolean>;
}

const filled = (value: Text | undefined) =>
  value !== null && value !== undefined && value !== "" && value !== "0";

function values(data: Data): Values {
  const p = data.pconfig;
  const text = (name: string) => p[name] ?? "";
  return {
    port: data.serialports.includes(text("port")) ? text("port") : "",
    fudge1: text("fudge1"),
    stratum: text("stratum"),
    refid: text("refid"),
    flags: Object.fromEntries(
      FLAGS.map((flag) => [flag, filled(p[flag])]),
    ) as Record<Flag, boolean>,
  };
}

/** The form as the stock page posts it. */
export function form(current: Values, ports: boolean): Record<string, unknown> {
  const body: Record<string, unknown> = {};
  if (ports) body.port = current.port;
  body.fudge1 = current.fudge1;
  body.stratum = current.stratum;
  for (const flag of FLAGS) if (current.flags[flag]) body[flag] = "on";
  body.refid = current.refid;
  body.Submit = "Save";
  return body;
}

export function ServicesNtpdPps() {
  const t = useTranslations();
  const { data, current, setCurrent, reads, busy, answer, failure, save } =
    useLegacyPage<Data, Values>(PAGE, values);
  const [showHelp, setShowHelp] = useState(false);
  if (!data || !current)
    return (
      <Stack spacing={2}>
        <Messages failure={failure} />
        {!failure && <LinearProgress />}
      </Stack>
    );
  const set = (change: Partial<Values>) =>
    setCurrent({ ...current, ...change });
  const text = (name: "fudge1" | "stratum" | "refid", label: string) => (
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
            onChange={(event) =>
              set({ flags: { ...current.flags, [name]: event.target.checked } })
            }
          />
        }
      />
    </Box>
  );
  const ports = data.serialports.length > 0;
  const note = t(
    "At least 3 additional time sources should be configured under %sServices: NTP%s to reliably supply the time of each PPS pulse.",
  ).split("%s");
  return (
    <Stack spacing={2} key={reads}>
      <Messages answer={answer} failure={failure} />
      <Paper variant="outlined">
        <Table sx={STACKED_TABLE} size="small">
          <FormHead
            title={t("NTP PPS Configuration")}
            showHelp={showHelp}
            onShowHelp={setShowHelp}
          />
          <TableBody sx={STACKED_BODY}>
            {ports && (
              <Row
                title={t("Serial port")}
                showHelp={showHelp}
                help={t(
                  "All serial ports are listed, be sure to pick the port with the PPS source attached.",
                )}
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
              </Row>
            )}
            <Row
              title={`${t("Fudge time")} (${t("seconds")})`}
              showHelp={showHelp}
              help={`${t("Fudge time is used to specify the PPS signal offset from the actual second such as the transmission delay between the transmitter and the receiver.")} (${t("default")}: 0.0).`}
            >
              {text("fudge1", "Fudge time")}
            </Row>
            <Row
              title={t("Stratum")}
              showHelp={showHelp}
              help={
                <>
                  {t("(0-16)")}
                  <br />
                  {`${t("This may be used to change the PPS Clock stratum")} (${t("default")}: 0). ${t("This may be useful if, for some reason, you want ntpd to prefer a different clock and just monitor this source.")}`}
                </>
              }
            >
              {text("stratum", "Stratum")}
            </Row>
            <Row
              title={t("Flags")}
              showHelp={showHelp}
              help={t(
                "Normally there should be no need to change these options from the defaults.",
              )}
            >
              {flag(
                "flag2",
                t(
                  "Enable falling edge PPS signal processing (default: rising edge).",
                ),
              )}
              {flag(
                "flag3",
                t("Enable kernel PPS clock discipline (default: disabled)."),
              )}
              {flag(
                "flag4",
                t(
                  "Record a timestamp once for each second, useful for constructing Allan deviation plots (default: disabled).",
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
                  {`${t("This may be used to change the PPS Clock ID")} (${t("default")}: PPS).`}
                </>
              }
            >
              {text("refid", "Clock ID")}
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
                  "Devices with a Pulse Per Second output such as radios that receive a time signal from DCF77 (DE), JJY (JP), MSF (GB) or WWVB (US) may be used as a PPS reference for NTP.",
                )}{" "}
                {t(
                  "A serial GPS may also be used, but the serial GPS driver would usually be the better option.",
                )}{" "}
                {t(
                  "A PPS signal only provides a reference to the change of a second, so at least one other source to number the seconds is required.",
                )}
                <br />
                <br />
                <strong>{t("Note")}:</strong> {note[0]}
                <Link href="/services_ntpd.php">{note[1]}</Link>
                {note[2]}
              </TableCell>
            </TableRow>
          </TableFooter>
        </Table>
      </Paper>
    </Stack>
  );
}
