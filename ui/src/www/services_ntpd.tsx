// www/services_ntpd.php: Services: Network Time: General, over
// /ferrowall/www/services_ntpd.php. The server rows (network, prefer, pool, iburst, do not
// use; a `*.pool.ntp.org` host's pool box ticked and fixed), client mode, the listen
// interfaces, orphan mode, maxclock, the graphs and syslog switches, and behind "Advanced"
// the statistics logs, the access restrictions (five of them shown ticked when stored
// empty), the leap-second table or a file (read here and posted as `leapfile`, its text)
// and the custom options. Save posts the form as the stock page's does: a row's boxes
// carry its host, an unticked box is absent.
import AddIcon from "@mui/icons-material/Add";
import RemoveIcon from "@mui/icons-material/Remove";
import Box from "@mui/material/Box";
import Checkbox from "@mui/material/Checkbox";
import FormControlLabel from "@mui/material/FormControlLabel";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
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
import { STACKED_BODY, STACKED_TABLE } from "../table/stack";

const PAGE = "/ferrowall/www/services_ntpd.php";

type Text = string | null;

interface Data {
  pconfig: Record<string, Text | boolean | string[]> & {
    interface: string[];
    noquery: boolean;
    timeservers_host: string[];
    timeservers_noselect: string[];
    timeservers_prefer: string[];
    timeservers_iburst: string[];
    timeservers_ispool: string[];
  };
  interfaces: [string, string][];
}

interface Server {
  /** The row's own identity while the page is open (its key); not posted. */
  id: string;
  host: string;
  prefer: boolean;
  ispool: boolean;
  iburst: boolean;
  noselect: boolean;
  /** The host the row was drawn with, when it is a `*.pool.ntp.org` one: its pool box is
   * ticked and disabled, and the stock row's hidden `timeservers_ispool[]` input posts this
   * host, whatever the host field says by then. */
  pooled?: string;
}

/** The switches posted as "on" when ticked; five are stored inverted. */
const SWITCHES = [
  "clientmode",
  "statsgraph",
  "logpeer",
  "logsys",
  "clockstats",
  "loopstats",
  "peerstats",
  "kod",
  "limited",
  "nomodify",
  "noquery",
  "noserve",
  "nopeer",
  "notrap",
] as const;
type Switch = (typeof SWITCHES)[number];
const INVERTED: Switch[] = ["kod", "limited", "nomodify", "nopeer", "notrap"];

interface Values {
  servers: Server[];
  switches: Record<Switch, boolean>;
  interfaces: string[];
  orphan: string;
  maxclock: string;
  leapsec: string;
  leapfile?: string;
  custom_options: string;
}

/** PHP's `!empty()` of a stored value. */
const filled = (value: unknown) =>
  value !== null &&
  value !== undefined &&
  value !== false &&
  value !== "" &&
  value !== "0" &&
  !(Array.isArray(value) && value.length === 0);

/** A new row's identity: rows are added, removed and edited in place. */
let rowsMade = 0;
const rowId = () => {
  rowsMade += 1;
  return `server ${String(rowsMade)}`;
};

const blank = (): Server => ({
  id: rowId(),
  host: "",
  prefer: false,
  ispool: false,
  iburst: false,
  noselect: false,
});

function values(data: Data): Values {
  const p = data.pconfig;
  const hosts = p.timeservers_host.length > 0 ? p.timeservers_host : [""];
  const switches = Object.fromEntries(
    SWITCHES.map((name) => [
      name,
      name === "noquery"
        ? p.noquery
        : INVERTED.includes(name)
          ? !filled(p[name])
          : filled(p[name]),
    ]),
  ) as Record<Switch, boolean>;
  const text = (name: string) => {
    const value = p[name];
    return typeof value === "string" ? value : "";
  };
  return {
    servers: hosts.map((host) => ({
      id: rowId(),
      host,
      prefer: p.timeservers_prefer.includes(host),
      ispool: p.timeservers_ispool.includes(host),
      iburst: p.timeservers_iburst.includes(host),
      noselect: p.timeservers_noselect.includes(host),
      ...(/\.pool\.ntp\.org$/.test(host) ? { pooled: host } : {}),
    })),
    switches,
    interfaces: p.interface,
    orphan: text("orphan"),
    maxclock: text("maxclock"),
    leapsec: text("leapsec"),
    custom_options: text("custom_options"),
  };
}

/** The form as the stock page posts it. */
export function form(current: Values): Record<string, unknown> {
  const body: Record<string, unknown> = {};
  const lists: Record<string, string[]> = {
    timeservers_host: [],
    timeservers_prefer: [],
    timeservers_ispool: [],
    timeservers_iburst: [],
    timeservers_noselect: [],
  };
  for (const server of current.servers) {
    lists.timeservers_host?.push(server.host);
    if (server.prefer) lists.timeservers_prefer?.push(server.host);
    if (server.pooled !== undefined)
      lists.timeservers_ispool?.push(server.pooled);
    else if (server.ispool) lists.timeservers_ispool?.push(server.host);
    if (server.iburst) lists.timeservers_iburst?.push(server.host);
    if (server.noselect) lists.timeservers_noselect?.push(server.host);
  }
  for (const [name, list] of Object.entries(lists))
    if (list.length > 0) body[name] = list;
  if (current.interfaces.length > 0) body.interface = current.interfaces;
  body.orphan = current.orphan;
  body.maxclock = current.maxclock;
  for (const name of SWITCHES) if (current.switches[name]) body[name] = "on";
  body.leapsec = current.leapsec;
  body.custom_options = current.custom_options;
  if (current.leapfile !== undefined) body.leapfile = current.leapfile;
  body.Submit = "Save";
  return body;
}

export function ServicesNtpd() {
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
  const server = (at: number, change: Partial<Server>) =>
    setCurrent({
      ...current,
      servers: current.servers.map((row, index) =>
        index === at ? { ...row, ...change } : row,
      ),
    });
  const remove = (at: number) =>
    setCurrent({
      ...current,
      servers:
        current.servers.length === 1
          ? [blank()]
          : current.servers.filter((_, index) => index !== at),
    });
  const toggle = (name: Switch, label: string) => (
    <Box key={name}>
      <FormControlLabel
        label={label}
        control={
          <Checkbox
            checked={current.switches[name]}
            onChange={(event) =>
              setCurrent({
                ...current,
                switches: { ...current.switches, [name]: event.target.checked },
              })
            }
          />
        }
      />
    </Box>
  );
  const box = (at: number, name: keyof Server, label: string) => {
    const row = current.servers[at] ?? blank();
    const fixed = name === "ispool" && row.pooled !== undefined;
    return (
      <TableCell>
        <Checkbox
          size="small"
          checked={fixed || Boolean(row[name])}
          disabled={fixed}
          slotProps={{ input: { "aria-label": label } }}
          onChange={(event) => server(at, { [name]: event.target.checked })}
        />
      </TableCell>
    );
  };
  return (
    <Stack spacing={2} key={reads}>
      <Messages answer={answer} failure={failure} />
      <Paper variant="outlined">
        <Table sx={STACKED_TABLE} size="small">
          <FormHead
            title={t("NTP Server Configuration")}
            showHelp={showHelp}
            onShowHelp={setShowHelp}
          />
          <TableBody sx={STACKED_BODY}>
            <Row
              title={t("Time servers")}
              showHelp={showHelp}
              help={
                <>
                  {t(
                    "For best results three to five servers should be configured here.",
                  )}{" "}
                  {t(
                    "When no servers are specified NTP will be completely disabled.",
                  )}
                  <br />
                  {t(
                    'The "prefer" option indicates that NTP should favor the use of this server more than all others.',
                  )}
                  <br />
                  {t(
                    'The "pool" option marks this entry as a pool hostname, allowing NTP to resolve and use multiple servers from it.',
                  )}
                  <br />
                  {t(
                    'The "iburst" option enables faster clock synchronisation on startup at the expense of the peer.',
                  )}
                  <br />
                  {t(
                    'The "do not use" option indicates that NTP should not use this server for time, but stats for this server will be collected and displayed.',
                  )}
                </>
              }
            >
              <Box sx={{ overflowX: "auto", maxWidth: "100%" }}>
                <Table size="small">
                  <TableHead>
                    <TableRow>
                      <TableCell />
                      <TableCell>{t("Network")}</TableCell>
                      <TableCell>{t("Prefer")}</TableCell>
                      <TableCell>{t("Pool")}</TableCell>
                      <TableCell>{t("Iburst")}</TableCell>
                      <TableCell>{t("Do not use")}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {current.servers.map((row, at) => (
                      <TableRow key={row.id}>
                        <TableCell>
                          <IconButton
                            size="small"
                            aria-label="Remove server"
                            onClick={() => remove(at)}
                          >
                            <RemoveIcon fontSize="small" />
                          </IconButton>
                        </TableCell>
                        <TableCell>
                          <TextField
                            size="small"
                            value={row.host}
                            slotProps={{
                              htmlInput: { "aria-label": "Network" },
                            }}
                            onChange={(event) =>
                              server(at, { host: event.target.value })
                            }
                          />
                        </TableCell>
                        {box(at, "prefer", "Prefer")}
                        {box(at, "ispool", "Pool")}
                        {box(at, "iburst", "Iburst")}
                        {box(at, "noselect", "Do not use")}
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </Box>
              <IconButton
                size="small"
                aria-label="Add server"
                onClick={() =>
                  setCurrent({
                    ...current,
                    servers: [...current.servers, blank()],
                  })
                }
              >
                <AddIcon fontSize="small" />
              </IconButton>
            </Row>
            <Row title={t("Client mode")} showHelp={false}>
              {toggle(
                "clientmode",
                t("Quit NTP server immediately after time synchronisation"),
              )}
            </Row>
            <Row
              title={t("Interfaces")}
              showHelp={showHelp}
              help={t("Interfaces to listen on and send outgoing queries.")}
            >
              <TextField
                select
                size="small"
                value={current.interfaces}
                // bootstrap-select shows its title while nothing is chosen.
                helperText={
                  current.interfaces.length === 0
                    ? t("All (recommended)")
                    : undefined
                }
                slotProps={{
                  select: { multiple: true, native: true },
                  htmlInput: {
                    "aria-label": t("Interfaces"),
                    title: t("All (recommended)"),
                  },
                }}
                onChange={(event) =>
                  setCurrent({
                    ...current,
                    interfaces: Array.from(
                      (event.target as unknown as HTMLSelectElement)
                        .selectedOptions,
                      (option) => option.value,
                    ),
                  })
                }
              >
                {data.interfaces.map(([name, descr]) => (
                  <option key={name} value={name}>
                    {descr}
                  </option>
                ))}
              </TextField>
            </Row>
            <Row
              title={t("Orphan mode")}
              showHelp={showHelp}
              help={
                <>
                  {t("(0-15)")}
                  <br />
                  {t(
                    "Orphan mode allows the system clock to be used when no other clocks are available. The number here specifies the stratum reported during orphan mode and should normally be set to a number high enough to insure that any other servers available to clients are preferred over this server.",
                  )}
                </>
              }
            >
              <TextField
                size="small"
                value={current.orphan}
                placeholder="12"
                slotProps={{ htmlInput: { "aria-label": "orphan" } }}
                onChange={(event) =>
                  setCurrent({ ...current, orphan: event.target.value })
                }
              />
            </Row>
            <Row
              title={t("Maxclock")}
              showHelp={showHelp}
              help={
                <>
                  {t("(2-99)")}
                  <br />
                  {t(
                    "Specify the maximum number of servers retained by the server discovery schemes. The default is 10, which should typically be changed. This should be an odd number (to most effectively outvote falsetickers) typically two or three more than minclock (1), plus the number of pool entries. The pool entries must be added as maxclock, but not minclock, which also counts the pool entries themselves. For example, tos maxclock 11 with four pool lines would keep 7 associations.",
                  )}
                </>
              }
            >
              <TextField
                size="small"
                value={current.maxclock}
                placeholder="10"
                slotProps={{ htmlInput: { "aria-label": "maxclock" } }}
                onChange={(event) =>
                  setCurrent({ ...current, maxclock: event.target.value })
                }
              />
            </Row>
            <Row title={t("NTP graphs")} showHelp={false}>
              {toggle("statsgraph", t("Enable RRD graphs of NTP statistics"))}
            </Row>
            <Row
              title={t("Syslog logging")}
              showHelp={showHelp}
              help={
                <>
                  {t(
                    "These options enable additional messages from NTP to be written to the System Log",
                  )}{" "}
                  (
                  <Link href="/ui/diagnostics/log/core/ntpd">
                    {t("Status > System Logs > NTP")}
                  </Link>
                  ).
                </>
              }
            >
              {toggle("logpeer", t("Enable logging of peer messages"))}
              {toggle("logsys", t("Enable logging of system messages"))}
            </Row>
            <Row title={t("Statistics logging")} showHelp={false}>
              <Advanced caption={t("Show statistics logging options")}>
                <Typography variant="body2">
                  {t(
                    "These options will create persistent daily log files in /var/log/ntp.",
                  )}
                </Typography>
                {toggle(
                  "clockstats",
                  t("Enable logging of reference clock statistics"),
                )}
                {toggle(
                  "loopstats",
                  t("Enable logging of clock discipline statistics"),
                )}
                {toggle(
                  "peerstats",
                  t("Enable logging of NTP peer statistics"),
                )}
              </Advanced>
            </Row>
            <Row title={t("Access restrictions")} showHelp={false}>
              <Advanced caption={t("Show access restriction options")}>
                <Typography variant="body2">
                  {t("These options control access to NTP.")}
                </Typography>
                {toggle("kod", t("Enable Kiss-o'-death packets"))}
                {toggle("limited", t("Enable Rate limiting"))}
                {toggle(
                  "nomodify",
                  t(
                    "Deny state modifications (i.e. run time configuration) by ntpq and ntpdc",
                  ),
                )}
                {toggle("noquery", t("Disable ntpq and ntpdc queries"))}
                {toggle(
                  "noserve",
                  t("Disable all except ntpq and ntpdc queries"),
                )}
                {toggle(
                  "nopeer",
                  t("Deny packets that attempt a peer association"),
                )}
                {toggle(
                  "notrap",
                  t("Deny mode 6 control message trap service"),
                )}
              </Advanced>
            </Row>
            <Row title={t("Leap seconds")} showHelp={false}>
              <Advanced caption={t("Show Leap second configuration")}>
                <Typography variant="body2">
                  {t(
                    "A leap second file allows NTP to advertise an upcoming leap second addition or subtraction.",
                  )}{" "}
                  {t(
                    "Normally this is only useful if this server is a stratum 1 time server.",
                  )}
                </Typography>
                <Typography variant="body2">
                  {t("Enter Leap second configuration as text:")}
                </Typography>
                <TextField
                  multiline
                  minRows={7}
                  fullWidth
                  value={current.leapsec}
                  slotProps={{ htmlInput: { "aria-label": "leapsec" } }}
                  onChange={(event) =>
                    setCurrent({ ...current, leapsec: event.target.value })
                  }
                />
                <Typography variant="body2">
                  <strong>{t("Or")}</strong>, {t("select a file to upload:")}
                </Typography>
                <input
                  type="file"
                  aria-label="Leap second file"
                  onChange={(event) => {
                    const file = event.target.files?.[0];
                    if (file)
                      void file
                        .text()
                        .then((text) =>
                          setCurrent(
                            (now) => now && { ...now, leapfile: text },
                          ),
                        );
                  }}
                />
              </Advanced>
            </Row>
            <Row title={t("Advanced")} showHelp={false}>
              <Advanced
                caption={t("Show advanced option")}
                open={current.custom_options !== ""}
              >
                <Typography component="strong" sx={{ fontWeight: 600 }}>
                  {t("Advanced")}
                </Typography>
                <TextField
                  multiline
                  minRows={6}
                  fullWidth
                  value={current.custom_options}
                  slotProps={{ htmlInput: { "aria-label": "custom_options" } }}
                  onChange={(event) =>
                    setCurrent({
                      ...current,
                      custom_options: event.target.value,
                    })
                  }
                />
                <Typography variant="body2">
                  {t(
                    "This option will be removed in the future due to being insecure by nature. In the mean time only full administrators are allowed to change this setting.",
                  )}
                  <br />
                  {t(
                    "Enter any additional options you would like to add to the network time configuration here, separated by a space or newline.",
                  )}
                </Typography>
              </Advanced>
            </Row>
            <SaveRow busy={busy} onSave={() => void save(form(current))} />
          </TableBody>
        </Table>
      </Paper>
    </Stack>
  );
}
