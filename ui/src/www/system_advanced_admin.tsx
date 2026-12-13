// www/system_advanced_admin.php: System: Settings: Administration, over
// /ferrowall/www/system_advanced_admin.php. Its sections (Web GUI, Secure Shell, Console,
// Shell, Authentication, Deployment) with the fields the stock form posts; after a save the
// saved message, or, when the web GUI restarts, the page's reload notice with its address.
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import CircularProgress from "@mui/material/CircularProgress";
import Dialog from "@mui/material/Dialog";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControl from "@mui/material/FormControl";
import FormControlLabel from "@mui/material/FormControlLabel";
import FormHelperText from "@mui/material/FormHelperText";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Paper from "@mui/material/Paper";
import Radio from "@mui/material/Radio";
import RadioGroup from "@mui/material/RadioGroup";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import {
  Fragment,
  useEffect,
  useId,
  useState,
  type ChangeEvent,
  type ReactNode,
} from "react";
import { call } from "../api";
import { ActionBar } from "../forms/ActionBar";
import { describe } from "../forms/describe";
import { Markup } from "../forms/markup";
import { useTranslations } from "../i18n";
import { useRequest } from "../request";
import { InputErrors } from "./InputErrors";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_HEAD,
  STACKED_ROW,
  STACKED_TABLE,
  WRAP_HELP,
  stackedLabel,
} from "../table/stack";

const PAGE = "/ferrowall/www/system_advanced_admin.php";

interface Data {
  pconfig: Record<string, unknown>;
  interfaces: { name: string; descr: string }[];
  certs: { refid: string; descr: string }[];
  authmodes: string[];
  ciphers: Record<string, { description?: string }>;
  ssh: Record<string, string[] | undefined>;
  groups: string[];
  rekey_limits: string[];
}

interface Answer {
  result: "saved" | "failed";
  savemsg?: string;
  failed_steps?: string[];
  input_errors?: string[];
  restart_url?: string | null;
}

/** The fields posted as text, with "" for nothing. */
const TEXTS = [
  "webguiproto",
  "webguiport",
  "ssl-certref",
  "compression",
  "session_timeout",
  "althostnames",
  "sshport",
  "ssh-rekeylimit",
  "primaryconsole",
  "secondaryconsole",
  "serialspeed",
  "autologout",
  "sudo_allow_wheel",
  "sudo_allow_group",
  "deployment",
];

/** The checkboxes, posted as "yes" when ticked and left out when not. */
const FLAGS = [
  "ssl-hsts",
  "disablehttpredirect",
  "quietlogin",
  "nodnsrebindcheck",
  "httpaccesslog",
  "loglighttpd",
  "nohttpreferercheck",
  "noroot",
  "enablesshd",
  "sshdpermitrootlogin",
  "sshpasswordauth",
  "disableconsolemenu",
  "usevirtualterminal",
  "serialusb",
];

/** The multiple selects, posted as lists. */
const LISTS = [
  "ssl-ciphers",
  "webguiinterfaces",
  "sshinterfaces",
  "ssh-kex",
  "ssh-ciphers",
  "ssh-macs",
  "ssh-keys",
  "ssh-keysig",
  "authmode",
  "user_allow_gen_token",
];

const SERIAL_SPEEDS = [
  "1500000",
  "115200",
  "57600",
  "38400",
  "19200",
  "14400",
  "9600",
];

interface Values {
  text: Record<string, string>;
  flags: Record<string, boolean>;
  lists: Record<string, string[]>;
}

function values(data: Data): Values {
  const p = data.pconfig;
  const str = (value: unknown) => (typeof value === "string" ? value : "");
  const text = Object.fromEntries(TEXTS.map((name) => [name, str(p[name])]));
  // The selects show their first option when nothing they offer is stored.
  text.webguiproto ||= "http";
  text["ssl-certref"] ||= data.certs[0]?.refid ?? "";
  text.primaryconsole ||= "video";
  text.serialspeed ||= "115200";
  const flags = Object.fromEntries(
    FLAGS.map((name) => [
      name,
      name === "enablesshd" ? str(p[name]) !== "" : p[name] === true,
    ]),
  );
  const lists = Object.fromEntries(
    LISTS.map((name) => [
      name,
      Array.isArray(p[name])
        ? p[name].filter((item): item is string => typeof item === "string")
        : [],
    ]),
  );
  return { text, flags, lists };
}

function form(current: Values): Record<string, unknown> {
  const body: Record<string, unknown> = { ...current.text };
  for (const flag of FLAGS) if (current.flags[flag]) body[flag] = "yes";
  for (const list of LISTS) {
    const items = current.lists[list] ?? [];
    if (items.length) body[list] = items;
  }
  return body;
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Paper variant="outlined">
      <Table size="small" sx={STACKED_TABLE}>
        <TableHead sx={STACKED_HEAD}>
          <TableRow sx={STACKED_ROW}>
            <TableCell sx={STACKED_CELL} colSpan={2}>
              <Typography component="h2" sx={{ fontWeight: 600 }}>
                {title}
              </Typography>
            </TableCell>
          </TableRow>
        </TableHead>
        <TableBody sx={STACKED_BODY}>{children}</TableBody>
      </Table>
    </Paper>
  );
}

function Row({ title, children }: { title: string; children: ReactNode }) {
  return (
    <TableRow sx={STACKED_ROW}>
      <TableCell sx={{ ...stackedLabel("22%"), verticalAlign: "top" }}>
        {title}
      </TableCell>
      <TableCell sx={STACKED_CELL}>{children}</TableCell>
    </TableRow>
  );
}

export function SystemAdvancedAdmin() {
  const t = useTranslations();
  const noticeId = useId();
  const [data, setData] = useState<Data>();
  const [current, setCurrent] = useState<Values>();
  // The page, read again after a save.
  const [request, readAgain] = useRequest({ page: PAGE });
  const [busy, setBusy] = useState(false);
  const [answer, setAnswer] = useState<Answer>();
  const [failure, setFailure] = useState<string>();
  const [crypto, setCrypto] = useState(false);
  useEffect(() => {
    call<Data>("GET", request.page).then(
      (found) => {
        setData(found);
        setCurrent(values(found));
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, [request]);

  if (!data || !current)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );

  const setText = (name: string, value: string) =>
    setCurrent({ ...current, text: { ...current.text, [name]: value } });
  const textField = (name: string, label: string, help?: string) => (
    <TextField
      size="small"
      label={label}
      value={current.text[name] ?? ""}
      onChange={(event) => setText(name, event.target.value)}
      helperText={help}
      slotProps={{ formHelperText: { sx: WRAP_HELP } }}
    />
  );
  const flag = (name: string, label: string) => (
    <FormControlLabel
      label={label}
      control={
        <Checkbox
          checked={current.flags[name] ?? false}
          onChange={(event) =>
            setCurrent({
              ...current,
              flags: { ...current.flags, [name]: event.target.checked },
            })
          }
        />
      }
    />
  );
  const select = (name: string, label: string, options: [string, string][]) => (
    <Select
      label={label}
      value={current.text[name] ?? ""}
      options={options}
      onChange={(value) => setText(name, value)}
    />
  );
  const multiple = (
    name: string,
    label: string,
    options: [string, string][],
    none = t("Nothing selected"),
  ) => (
    <Multiple
      label={label}
      value={current.lists[name] ?? []}
      options={options}
      none={none}
      onChange={(chosen) =>
        setCurrent({ ...current, lists: { ...current.lists, [name]: chosen } })
      }
    />
  );
  const same = (items: string[] | undefined): [string, string][] =>
    (items ?? []).map((item) => [item, item]);
  const interfaces: [string, string][] = data.interfaces.map((i) => [
    i.name,
    i.descr,
  ]);
  const save = async () => {
    setBusy(true);
    setFailure(undefined);
    try {
      const saved = await call<Answer>("POST", PAGE, form(current));
      setAnswer(saved);
      if (saved.result === "saved" && !saved.restart_url) readAgain();
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };
  const restart = answer?.result === "saved" ? answer.restart_url : null;

  return (
    <Stack spacing={2}>
      {answer?.result === "failed" && (
        <InputErrors errors={answer.input_errors ?? []} />
      )}
      {answer?.result === "saved" && !restart && answer.savemsg && (
        <Alert severity="info">
          <Markup html={answer.savemsg} />
        </Alert>
      )}
      {answer?.result === "saved" && (answer.failed_steps ?? []).length > 0 && (
        <Alert severity="warning">
          {(answer.failed_steps ?? []).join(", ")}
        </Alert>
      )}
      {failure && <Alert severity="error">{failure}</Alert>}
      <Section title={t("Web GUI")}>
        <Row title={t("Protocol")}>
          <RadioGroup
            row
            value={current.text.webguiproto ?? "http"}
            onChange={(event) => setText("webguiproto", event.target.value)}
          >
            <FormControlLabel
              value="http"
              control={<Radio />}
              label={t("HTTP")}
            />
            <FormControlLabel
              value="https"
              control={<Radio />}
              label={t("HTTPS")}
              disabled={data.certs.length === 0}
            />
          </RadioGroup>
        </Row>
        <Row title={t("SSL Certificate")}>
          {select(
            "ssl-certref",
            t("SSL Certificate"),
            data.certs.map((cert) => [cert.refid, cert.descr]),
          )}
        </Row>
        <Row title={t("SSL Ciphers")}>
          {multiple(
            "ssl-ciphers",
            t("SSL Ciphers"),
            Object.entries(data.ciphers).map(([cipher, settings]) => [
              cipher,
              settings.description ?? cipher,
            ]),
            t("System defaults"),
          )}
        </Row>
        <Row title={t("HTTP Strict Transport Security")}>
          {flag("ssl-hsts", t("Enable HTTP Strict Transport Security"))}
        </Row>
        <Row title={t("TCP port")}>
          {textField("webguiport", t("TCP port"))}
        </Row>
        <Row title={t("HTTP Redirect")}>
          {flag("disablehttpredirect", t("Disable web GUI redirect rule"))}
        </Row>
        <Row title={t("Login Messages")}>
          {flag(
            "quietlogin",
            t("Disable logging of web GUI successful logins"),
          )}
        </Row>
        <Row title={t("Session Timeout")}>
          {textField("session_timeout", t("Session Timeout"))}
        </Row>
        <Row title={t("DNS Rebind Check")}>
          {flag("nodnsrebindcheck", t("Disable DNS Rebinding Checks"))}
        </Row>
        <Row title={t("Alternate Hostnames")}>
          {textField("althostnames", t("Alternate Hostnames"))}
        </Row>
        <Row title={t("HTTP Compression")}>
          {select("compression", t("HTTP Compression"), [
            ["", t("Off")],
            ["1", t("Low")],
            ["5", t("Medium")],
            ["9", t("High")],
          ])}
        </Row>
        <Row title={t("Access log")}>
          {flag("httpaccesslog", t("Enable access log"))}
        </Row>
        <Row title={t("Server Log")}>
          {flag("loglighttpd", t("Log server errors"))}
        </Row>
        <Row title={t("Listen Interfaces")}>
          {multiple(
            "webguiinterfaces",
            t("Listen Interfaces"),
            interfaces,
            t("All (recommended)"),
          )}
        </Row>
        <Row title={t("HTTP_REFERER enforcement")}>
          {flag(
            "nohttpreferercheck",
            t("Disable HTTP_REFERER enforcement check"),
          )}
        </Row>
      </Section>
      <Section title={t("Secure Shell")}>
        <Row title={t("Secure Shell Server")}>
          {flag("enablesshd", t("Enable Secure Shell"))}
        </Row>
        <Row title={t("Root Login")}>
          {flag("sshdpermitrootlogin", t("Permit root user login"))}
        </Row>
        <Row title={t("Authentication Method")}>
          {flag("sshpasswordauth", t("Permit password login"))}
        </Row>
        <Row title={t("SSH port")}>{textField("sshport", t("SSH port"))}</Row>
        <Row title={t("Listen Interfaces")}>
          {multiple(
            "sshinterfaces",
            `${t("Listen Interfaces")} (SSH)`,
            interfaces,
            t("All (recommended)"),
          )}
        </Row>
        <Row title={t("Advanced")}>
          <Button
            size="small"
            variant="outlined"
            onClick={() => setCrypto(!crypto)}
          >
            {t("Show cryptographic overrides")}
          </Button>
        </Row>
        {crypto && (
          <>
            <Row title={t("Key exchange algorithms")}>
              {multiple(
                "ssh-kex",
                t("Key exchange algorithms"),
                same(data.ssh.kex),
                t("System defaults"),
              )}
            </Row>
            <Row title={t("Ciphers")}>
              {multiple(
                "ssh-ciphers",
                t("Ciphers"),
                same(data.ssh.cipher),
                t("System defaults"),
              )}
            </Row>
            <Row title={t("MACs")}>
              {multiple(
                "ssh-macs",
                t("MACs"),
                same(data.ssh.mac),
                t("System defaults"),
              )}
            </Row>
            <Row title={t("Host key algorithms")}>
              {multiple(
                "ssh-keys",
                t("Host key algorithms"),
                same(data.ssh.key),
                t("System defaults"),
              )}
            </Row>
            <Row title={t("Public key signature algorithms")}>
              {multiple(
                "ssh-keysig",
                t("Public key signature algorithms"),
                same(data.ssh["key-sig"]),
                t("System defaults"),
              )}
            </Row>
          </>
        )}
        <Row title={t("Rekey Limit")}>
          {select(
            "ssh-rekeylimit",
            t("Rekey Limit"),
            data.rekey_limits.map((limit) => [
              limit,
              limit === "" ? t("System defaults") : limit,
            ]),
          )}
        </Row>
      </Section>
      <Section title={t("Console")}>
        <Row title={t("Console driver")}>
          {flag(
            "usevirtualterminal",
            t("Use the virtual terminal driver (vt)"),
          )}
        </Row>
        <Row title={t("Primary Console")}>
          {select("primaryconsole", t("Primary Console"), [
            ["video", t("VGA Console")],
            ["serial", t("Serial Console")],
            ["efi", t("EFI Console")],
            ["null", t("Mute Console")],
          ])}
        </Row>
        <Row title={t("Secondary Console")}>
          {select("secondaryconsole", t("Secondary Console"), [
            ["", t("None")],
            ["video", t("VGA Console")],
            ["serial", t("Serial Console")],
            ["efi", t("EFI Console")],
            ["null", t("Mute Console")],
          ])}
        </Row>
        <Row title={t("Serial Speed")}>
          {select(
            "serialspeed",
            t("Serial Speed"),
            SERIAL_SPEEDS.map((speed) => [speed, speed]),
          )}
        </Row>
        <Row title={t("USB-based serial")}>
          {flag("serialusb", t("Use USB-based serial ports"))}
        </Row>
        <Row title={t("Console menu")}>
          {flag("disableconsolemenu", t("Password protect the console menu"))}
        </Row>
      </Section>
      <Section title={t("Shell")}>
        <Row title={t("Inactivity timeout")}>
          {textField("autologout", t("Inactivity timeout"))}
        </Row>
      </Section>
      <Section title={t("Authentication")}>
        <Row title={t("Server")}>
          {multiple("authmode", t("Server"), same(data.authmodes))}
        </Row>
        <Row title={t("Sudo")}>
          <Stack direction="row" spacing={1}>
            {select("sudo_allow_wheel", t("Sudo"), [
              ["", t("Disallow")],
              ["1", t("Ask password")],
              ["2", t("No password")],
            ])}
            {select("sudo_allow_group", t("Sudo group"), [
              // The page leaves these untranslated.
              ["", "wheel"],
              ...data.groups.map((group): [string, string] => [
                group,
                `wheel, ${group}`,
              ]),
            ])}
          </Stack>
        </Row>
        <Row title={t("User OTP seed")}>
          {multiple(
            "user_allow_gen_token",
            t("User OTP seed"),
            same(data.groups),
          )}
        </Row>
      </Section>
      <Section title={t("Deployment")}>
        <Row title={t("Deployment type")}>
          {select("deployment", t("Deployment type"), [
            ["", t("Production")],
            ["development", t("Development")],
          ])}
        </Row>
        <Row title={t("Strict security")}>
          {flag(
            "noroot",
            t(
              "Make security stricter by running the web GUI as a non-root user. Requires a reboot to fully enforce file permissions.",
            ),
          )}
        </Row>
      </Section>
      <ActionBar>
        <Button
          variant="contained"
          disabled={busy}
          onClick={() => void save()}
          endIcon={busy ? <CircularProgress size={16} /> : null}
        >
          {t("Save")}
        </Button>
      </ActionBar>
      <Dialog open={Boolean(restart)} aria-labelledby={noticeId}>
        <DialogTitle id={noticeId}>{answer?.savemsg}</DialogTitle>
        <DialogContent>
          <Typography>
            {t("The web GUI is reloading at the moment, please wait...")}{" "}
            <CircularProgress size={14} />
          </Typography>
          <Typography sx={{ mt: 2 }}>
            {t("If the page does not reload go here:")}{" "}
            <Link href={restart ?? ""} target="_blank">
              {restart}
            </Link>
          </Typography>
        </DialogContent>
      </Dialog>
    </Stack>
  );
}

function Select({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: string;
  options: [string, string][];
  onChange: (value: string) => void;
}) {
  const id = useId();
  return (
    <FormControl size="small" sx={{ minWidth: { xs: 0, md: 240 } }}>
      <InputLabel shrink htmlFor={id}>
        {label}
      </InputLabel>
      <NativeSelect
        value={value}
        onChange={(event: ChangeEvent<HTMLSelectElement>) =>
          onChange(event.target.value)
        }
        input={<OutlinedInput label={label} notched />}
        inputProps={{ id }}
      >
        {options.map(([option, text]) => (
          <option key={option} value={option}>
            {text}
          </option>
        ))}
      </NativeSelect>
    </FormControl>
  );
}

function Multiple({
  label,
  value,
  options,
  none,
  onChange,
}: {
  label: string;
  value: string[];
  options: [string, string][];
  none: string;
  onChange: (value: string[]) => void;
}) {
  return (
    <FormControl size="small" sx={{ minWidth: { xs: 0, md: 240 } }}>
      <NativeSelect
        value={value}
        onChange={(event: ChangeEvent<HTMLSelectElement>) =>
          onChange(
            [...event.target.selectedOptions].map((option) => option.value),
          )
        }
        inputProps={{ "aria-label": label, multiple: true }}
      >
        {options.map(([option, text]) => (
          <option key={option} value={option}>
            {text}
          </option>
        ))}
      </NativeSelect>
      {/* bootstrap-select's button: "Nothing selected", or the chosen options in order. */}
      <FormHelperText>
        {value.length === 0
          ? none
          : options
              .filter(([option]) => value.includes(option))
              .map(([option, text], at) => (
                // Each option its own node and the separator between, as bootstrap-select
                // builds the button's title.
                <Fragment key={option}>
                  {at > 0 && ", "}
                  <span>{text}</span>
                </Fragment>
              ))}
      </FormHelperText>
    </FormControl>
  );
}
