// www/system_general.php: System: Settings: General, over /ferrowall/www/system_general.php.
// The page's fields as the stock form posts them (a ticked box as "yes", an unticked one
// left out, lists as lists); after a save the saved message, any backend step that failed,
// and the page read again; a refused save shows the page's input errors in its order.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Chip from "@mui/material/Chip";
import CircularProgress from "@mui/material/CircularProgress";
import FormControl from "@mui/material/FormControl";
import FormControlLabel from "@mui/material/FormControlLabel";
import FormHelperText from "@mui/material/FormHelperText";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import {
  useEffect,
  useId,
  useState,
  type ChangeEvent,
  type ReactNode,
} from "react";
import { call } from "../api";
import { ActionBar } from "../forms/ActionBar";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { useRequest } from "../request";
import { InputErrors } from "./InputErrors";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_HEAD,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
} from "../table/stack";

const PAGE = "/ferrowall/www/system_general.php";
const SERVERS = [1, 2, 3, 4, 5, 6, 7, 8];

type Pconfig = Record<string, unknown>;

interface Data {
  pconfig: Pconfig;
  timezones: string[];
  languages: Record<string, string>;
  themes: string[];
  gateways: { name: string; label: string }[];
  interfaces: { name: string; descr: string }[];
}

interface Answer {
  result: "saved" | "failed";
  savemsg?: string;
  failed_steps?: string[];
  input_errors?: string[];
}

/** The form's values, as the stock form holds them. */
interface Values {
  text: Record<string, string>;
  flags: Record<string, boolean>;
  lists: Record<string, string[]>;
  picture?: { data: string; name: string };
  deletePicture: boolean;
}

const FLAGS = [
  "prefer_ipv4",
  "dnsallowoverride",
  "dnslocalhost",
  "gw_switch_default",
];

const str = (value: unknown) => (typeof value === "string" ? value : "");
const strings = (value: unknown) =>
  Array.isArray(value)
    ? value.filter((item): item is string => typeof item === "string")
    : [];

/** A select shows its first option when nothing it offers is chosen. */
function shown(value: string, options: string[]): string {
  return options.includes(value) ? value : (options[0] ?? "");
}

function values(data: Data): Values {
  const p = data.pconfig;
  const text: Record<string, string> = {
    hostname: str(p.hostname),
    domain: str(p.domain),
    timezone: shown(str(p.timezone), data.timezones),
    language: shown(str(p.language), Object.keys(data.languages)),
    theme: shown(str(p.theme), data.themes),
  };
  for (const n of SERVERS) {
    text[`dns${String(n)}`] = str(p[`dns${String(n)}`]);
    text[`dns${String(n)}gw`] = str(p[`dns${String(n)}gw`]) || "none";
  }
  return {
    text,
    flags: Object.fromEntries(FLAGS.map((flag) => [flag, p[flag] === true])),
    lists: {
      dnssearchdomain: strings(p.dnssearchdomain),
      dnsallowoverride_exclude: strings(p.dnsallowoverride_exclude),
    },
    deletePicture: false,
  };
}

/** What the stock form posts for these values. */
function form(current: Values): Record<string, unknown> {
  const body: Record<string, unknown> = { ...current.text };
  for (const flag of FLAGS) if (current.flags[flag]) body[flag] = "yes";
  if (current.lists.dnssearchdomain?.length)
    body.dnssearchdomain = current.lists.dnssearchdomain;
  if (
    current.flags.dnsallowoverride &&
    current.lists.dnsallowoverride_exclude?.length
  )
    body.dnsallowoverride_exclude = current.lists.dnsallowoverride_exclude;
  if (current.picture) {
    body.picture = current.picture.data;
    body.picture_filename = current.picture.name;
  }
  if (current.deletePicture) body.del_picture = "true";
  return body;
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

export function SystemGeneral() {
  const t = useTranslations();
  const [data, setData] = useState<Data>();
  const [current, setCurrent] = useState<Values>();
  // The page, read again after a save.
  const [request, readAgain] = useRequest({ page: PAGE });
  const [busy, setBusy] = useState(false);
  const [answer, setAnswer] = useState<Answer>();
  const [failure, setFailure] = useState<string>();
  const [search, setSearch] = useState("");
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
  const text = (name: string) => current.text[name] ?? "";
  const setText = (name: string, value: string) =>
    setCurrent({ ...current, text: { ...current.text, [name]: value } });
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
  const searchDomains = current.lists.dnssearchdomain ?? [];
  const setList = (name: string, list: string[]) =>
    setCurrent({ ...current, lists: { ...current.lists, [name]: list } });
  const pick = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    if (!file) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    let binary = "";
    for (const byte of bytes) binary += String.fromCharCode(byte);
    setCurrent({
      ...current,
      picture: { data: btoa(binary), name: file.name },
    });
  };
  const save = async () => {
    setBusy(true);
    setFailure(undefined);
    try {
      const saved = await call<Answer>("POST", PAGE, form(current));
      setAnswer(saved);
      if (saved.result === "saved") readAgain();
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };
  const gatewayOptions: [string, string][] = [
    ["none", t("none")],
    ...data.gateways.map((gateway): [string, string] => [
      gateway.name,
      gateway.label,
    ]),
  ];

  return (
    <Stack spacing={2}>
      {answer?.result === "failed" && (
        <InputErrors errors={answer.input_errors ?? []} />
      )}
      {answer?.result === "saved" && answer.savemsg && (
        <Alert severity="info">{answer.savemsg}</Alert>
      )}
      {answer?.result === "saved" && (answer.failed_steps ?? []).length > 0 && (
        <Alert severity="warning">
          {(answer.failed_steps ?? []).join(", ")}
        </Alert>
      )}
      {failure && <Alert severity="error">{failure}</Alert>}
      <Paper variant="outlined">
        <Table sx={STACKED_TABLE} size="small">
          <TableHead sx={STACKED_HEAD}>
            <TableRow sx={STACKED_ROW}>
              <TableCell sx={STACKED_CELL} colSpan={2}>
                <Typography sx={{ fontWeight: 600 }}>{t("System")}</Typography>
              </TableCell>
            </TableRow>
          </TableHead>
          <TableBody sx={STACKED_BODY}>
            <Row title={t("Hostname")}>
              <TextField
                size="small"
                label={t("Hostname")}
                value={text("hostname")}
                onChange={(event) => setText("hostname", event.target.value)}
                helperText={t("Name of the firewall host, without domain part")}
              />
            </Row>
            <Row title={t("Domain")}>
              <TextField
                size="small"
                label={t("Domain")}
                value={text("domain")}
                onChange={(event) => setText("domain", event.target.value)}
              />
            </Row>
            <Row title={t("Time zone")}>
              <Select
                label={t("Time zone")}
                value={text("timezone")}
                options={data.timezones.map((zone) => [zone, zone])}
                onChange={(value) => setText("timezone", value)}
              />
            </Row>
            <Row title={t("Language")}>
              <Select
                label={t("Language")}
                value={text("language")}
                options={Object.entries(data.languages)}
                onChange={(value) => setText("language", value)}
              />
            </Row>
            <Row title={t("Theme")}>
              <Select
                label={t("Theme")}
                value={text("theme")}
                options={data.themes.map((theme) => [theme, theme])}
                onChange={(value) => setText("theme", value)}
              />
            </Row>
            <Row title={t("Picture")}>
              {data.pconfig.picture && !current.deletePicture ? (
                <Stack
                  direction="row"
                  spacing={1}
                  sx={{ alignItems: "center" }}
                >
                  <img
                    src="/system_general.php?getpic=true"
                    alt="Current file"
                    style={{ maxWidth: "25%", maxHeight: "25%" }}
                  />
                  <Button
                    onClick={() =>
                      setCurrent({ ...current, deletePicture: true })
                    }
                  >
                    {t("Remove")}
                  </Button>
                </Stack>
              ) : (
                <input
                  type="file"
                  aria-label={t("Picture")}
                  onChange={(event) => void pick(event)}
                />
              )}
            </Row>
          </TableBody>
        </Table>
      </Paper>
      <Paper variant="outlined">
        <Table sx={STACKED_TABLE} size="small">
          <TableHead sx={STACKED_HEAD}>
            <TableRow sx={STACKED_ROW}>
              <TableCell sx={STACKED_CELL} colSpan={2}>
                <Typography sx={{ fontWeight: 600 }}>
                  {t("Networking")}
                </Typography>
              </TableCell>
            </TableRow>
          </TableHead>
          <TableBody sx={STACKED_BODY}>
            <Row title={t("Prefer IPv4 over IPv6")}>
              {flag(
                "prefer_ipv4",
                t("Prefer to use IPv4 even if IPv6 is available"),
              )}
            </Row>
            <Row title={t("DNS servers")}>
              <Box sx={{ overflowX: "auto", maxWidth: "100%" }}>
                <Table size="small">
                  <TableHead>
                    <TableRow>
                      <TableCell>{t("DNS Server")}</TableCell>
                      <TableCell>{t("Use gateway")}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {SERVERS.map((n) => (
                      <TableRow key={n}>
                        <TableCell>
                          <TextField
                            size="small"
                            slotProps={{
                              htmlInput: {
                                "aria-label": `${t("DNS server")} ${String(n)}`,
                              },
                            }}
                            value={text(`dns${String(n)}`)}
                            onChange={(event) =>
                              setText(`dns${String(n)}`, event.target.value)
                            }
                          />
                        </TableCell>
                        <TableCell>
                          <Select
                            label={`${t("Use gateway")} ${String(n)}`}
                            value={text(`dns${String(n)}gw`)}
                            options={gatewayOptions}
                            onChange={(value) =>
                              setText(`dns${String(n)}gw`, value)
                            }
                          />
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </Box>
            </Row>
            <Row title={t("DNS search domain")}>
              <Stack spacing={1}>
                <Stack direction="row" spacing={1} sx={{ flexWrap: "wrap" }}>
                  {searchDomains.map((domain) => (
                    <Chip
                      key={domain}
                      label={domain}
                      onDelete={() =>
                        setList(
                          "dnssearchdomain",
                          searchDomains.filter((other) => other !== domain),
                        )
                      }
                    />
                  ))}
                </Stack>
                <Stack direction="row" spacing={1}>
                  <TextField
                    size="small"
                    label={t("Add")}
                    value={search}
                    onChange={(event) => setSearch(event.target.value)}
                  />
                  <Button
                    disabled={search.trim() === ""}
                    onClick={() => {
                      setList("dnssearchdomain", [
                        ...searchDomains,
                        search.trim(),
                      ]);
                      setSearch("");
                    }}
                  >
                    {t("Add")}
                  </Button>
                </Stack>
              </Stack>
            </Row>
            <Row title={t("DNS server options")}>
              <Stack>
                {flag(
                  "dnsallowoverride",
                  t(
                    "Allow DNS server list to be overridden by DHCP/PPP on WAN",
                  ),
                )}
                {current.flags.dnsallowoverride && (
                  <Box>
                    <Typography sx={{ fontWeight: 600 }}>
                      {t("Exclude interfaces")}
                    </Typography>
                    <NativeSelect
                      value={current.lists.dnsallowoverride_exclude ?? []}
                      inputProps={{
                        "aria-label": t("Exclude interfaces"),
                        multiple: true,
                      }}
                      onChange={(event: ChangeEvent<HTMLSelectElement>) =>
                        setList(
                          "dnsallowoverride_exclude",
                          [...event.target.selectedOptions].map(
                            (option) => option.value,
                          ),
                        )
                      }
                    >
                      {data.interfaces.map((iface) => (
                        <option key={iface.name} value={iface.name}>
                          {iface.descr}
                        </option>
                      ))}
                    </NativeSelect>
                    {(current.lists.dnsallowoverride_exclude ?? []).length ===
                      0 && (
                      // The stock selectpicker's noneSelectedText.
                      <FormHelperText>{t("Nothing selected")}</FormHelperText>
                    )}
                  </Box>
                )}
                {flag(
                  "dnslocalhost",
                  t(
                    "Do not use the local DNS service as a nameserver for this system",
                  ),
                )}
              </Stack>
            </Row>
            <Row title={t("Gateway switching")}>
              {flag("gw_switch_default", t("Allow default gateway switching"))}
            </Row>
          </TableBody>
        </Table>
      </Paper>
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
    </Stack>
  );
}
