// www/interfaces_ppps.php and www/interfaces_ppps_edit.php: Interfaces: Point-to-Point:
// Devices, over /ferrowall/www/. The link list with edit and delete; the edit page's link
// type, its ports (the serial ones for PPP, the interfaces otherwise), the settings each type
// shows as the page's script shows them, a row of addresses and link parameters per chosen
// port, and for PPP the service provider lists, asked of getserviceproviders.php as the
// page's script asks it. A save goes back to the list; a refused one keeps the form.
import AddIcon from "@mui/icons-material/Add";
import DeleteIcon from "@mui/icons-material/Delete";
import EditIcon from "@mui/icons-material/Edit";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import FormControl from "@mui/material/FormControl";
import FormControlLabel from "@mui/material/FormControlLabel";
import FormHelperText from "@mui/material/FormHelperText";
import IconButton from "@mui/material/IconButton";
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
import {
  useCallback,
  useEffect,
  useId,
  useState,
  type ChangeEvent,
  type ReactNode,
} from "react";
import { call, form } from "../api";
import { ActionBar } from "../forms/ActionBar";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { navigate } from "../navigation";
import { FailedSteps } from "./FailedSteps";
import { InputErrors } from "./InputErrors";
import { Confirm, PageLink } from "./links";
import { type ListColumn, ListTable } from "../table/ListTable";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_HEAD,
  STACKED_ROW,
  STACKED_TABLE,
  WRAP_HELP,
  stackedLabel,
} from "../table/stack";

const LIST = "/ferrowall/www/interfaces_ppps.php";
const EDIT = "/ferrowall/www/interfaces_ppps_edit.php";
const PROVIDERS = "/getserviceproviders.php";
const LIST_PAGE = "/interfaces_ppps.php";
const EDIT_PAGE = "/interfaces_ppps_edit.php";

interface Row {
  id: number;
  if: string;
  ports: string;
  descr: string;
}

interface Answer {
  result: string;
  input_errors?: string[];
  failed_steps?: string[];
}

export function InterfacesPpps() {
  const t = useTranslations();
  const [ppps, setPpps] = useState<Row[]>();
  const [deleting, setDeleting] = useState<number>();
  const [failure, setFailure] = useState<string>();

  const load = useCallback(() => {
    call<{ ppps: Row[] }>("GET", LIST).then(
      (found) => setPpps(found.ppps),
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);
  useEffect(load, [load]);

  const remove = async (id: number) => {
    setDeleting(undefined);
    try {
      await call<Answer>("POST", LIST, { action: "del", id: String(id) });
      load();
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };

  const edit = (ppp: Row) => navigate(`${EDIT_PAGE}?id=${String(ppp.id)}`);
  const add = (
    <PageLink
      href={EDIT_PAGE}
      label={t("Add")}
      icon={<AddIcon fontSize="small" />}
    />
  );
  const columns: ListColumn<Row>[] = [
    { id: "if", header: t("Interface"), cell: (ppp) => ppp.if },
    {
      id: "ports",
      header: t("Interface(s)/Port(s)"),
      cell: (ppp) => ppp.ports,
    },
    { id: "descr", header: t("Description"), cell: (ppp) => ppp.descr },
    {
      id: "commands",
      header: add,
      headerProps: { sx: { whiteSpace: "nowrap" } },
      cellProps: { sx: { whiteSpace: "nowrap" } },
      card: "hide",
      cell: (ppp) => (
        <>
          <PageLink
            href={`${EDIT_PAGE}?id=${String(ppp.id)}`}
            label={t("Edit")}
            icon={<EditIcon fontSize="small" />}
          />
          <IconButton
            aria-label={t("Delete")}
            title={t("Delete")}
            size="small"
            onClick={() => setDeleting(ppp.id)}
          >
            <DeleteIcon fontSize="small" />
          </IconButton>
        </>
      ),
    },
  ];

  if (!ppps)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  return (
    <Stack spacing={2}>
      {failure && <Alert severity="error">{failure}</Alert>}
      <Paper variant="outlined">
        <ListTable
          size="small"
          rows={ppps}
          rowKey={(ppp) => String(ppp.id)}
          open={edit}
          columns={columns}
          commands={(ppp) => [
            { command: "edit", label: t("Edit"), run: () => edit(ppp) },
            {
              command: "delete",
              label: t("Delete"),
              run: () => setDeleting(ppp.id),
            },
          ]}
          // The stock header's Add link has no column on a phone's cards.
          phoneHead={add}
        />
      </Paper>
      {deleting !== undefined && (
        <Confirm
          title={t("Point-to-Point")}
          question={t("Do you really want to delete this PPP interface?")}
          onNo={() => setDeleting(undefined)}
          onYes={() => void remove(deleting)}
        />
      )}
    </Stack>
  );
}

type Values = Record<string, unknown>;

interface EditData {
  id: number | null;
  pconfig: Values;
  serial: { port: string; descr: string }[];
  ports: { port: string; mac: string | null }[];
  types: [string, string][];
}

const TEXT_FIELDS = [
  "descr",
  "username",
  "password",
  "phone",
  "apn",
  "provider",
  "hostuniq",
  "apnum",
  "simpin",
  "pin-wait",
  "initstr",
  "connect-timeout",
  "idletimeout",
];
const CHECKBOXES = [
  "ondemand",
  "vjcomp",
  "tcpmssfix",
  "shortseq",
  "acfcomp",
  "protocomp",
];
/** A prefix length, 0 to 32 (26.7.10's order, so an untouched one posts 0). */
const BITS: [string, string][] = Array.from({ length: 33 }, (_, i) => [
  String(i),
  String(i),
]);
/** Each chosen port's fields, and what an untouched one posts. */
const PORT_FIELDS: [string, string][] = [
  ["localip", ""],
  ["subnet", "0"],
  ["gateway", ""],
  ["remotenet", "0"],
  ["bandwidth", ""],
  ["mtu", ""],
  ["mru", ""],
  ["mrru", ""],
];

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";
const items = (value: unknown) => (Array.isArray(value) ? value.map(text) : []);
const checked = (value: unknown) =>
  value === true || (text(value) !== "" && text(value) !== "0");

/** The page's script: the endpoint's lines, sorted as `Array.sort()` sorts them. */
async function lines(fields?: Record<string, string>): Promise<string[]> {
  return (await form(PROVIDERS, fields)).split("\n").sort();
}

function Select({
  label,
  value,
  options,
  onChange,
  multiple = false,
}: {
  label: string;
  value: string | string[];
  options: [string, string][];
  onChange: (value: string[]) => void;
  multiple?: boolean;
}) {
  const t = useTranslations();
  const id = useId();
  return (
    <FormControl size="small" sx={{ minWidth: { xs: 0, md: 240 } }}>
      <InputLabel shrink htmlFor={id}>
        {label}
      </InputLabel>
      <NativeSelect
        value={value}
        onChange={(event: ChangeEvent<HTMLSelectElement>) =>
          onChange(
            Array.from(event.target.selectedOptions, (option) => option.value),
          )
        }
        input={<OutlinedInput label={label} notched />}
        inputProps={{ id, multiple }}
      >
        {options.map(([option, caption]) => (
          <option key={option} value={option}>
            {caption}
          </option>
        ))}
      </NativeSelect>
      {multiple && value.length === 0 && (
        // The stock selectpicker's noneSelectedText.
        <FormHelperText>{t("Nothing selected")}</FormHelperText>
      )}
    </FormControl>
  );
}

function Row({ title, children }: { title: string; children: ReactNode }) {
  return (
    <TableRow sx={STACKED_ROW}>
      <TableCell sx={stackedLabel("22%")}>{title}</TableCell>
      <TableCell sx={STACKED_CELL}>{children}</TableCell>
    </TableRow>
  );
}

export function InterfacesPppsEdit() {
  const t = useTranslations();
  const [data, setData] = useState<EditData>();
  const [values, setValues] = useState<Values>();
  const [id, setId] = useState<number>();
  const [advanced, setAdvanced] = useState(false);
  const [countries, setCountries] = useState<[string, string][]>([]);
  const [providers, setProviders] = useState<string[]>();
  const [plans, setPlans] = useState<[string, string][]>();
  const [chosen, setChosen] = useState({
    country: "",
    provider: "",
    plan: "",
  });
  const [errors, setErrors] = useState<string[]>();
  const [failure, setFailure] = useState<string>();
  const [failedSteps, setFailedSteps] = useState<string[]>();
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    // The page edits the link `?id=` names, or a new one; its GET says which.
    call<EditData>("GET", `${EDIT}${window.location.search}`).then(
      (found) => {
        const shown = found.pconfig;
        setData(found);
        setId(found.id ?? undefined);
        setValues({
          ...shown,
          type: text(shown.type) || (found.types[0]?.[0] ?? ""),
        });
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);

  const type = text(values?.type);
  useEffect(() => {
    if (type !== "ppp") return;
    lines().then(
      (found) =>
        setCountries(
          found.map((line) => {
            const [name = "", code] = line.split(":");
            return [code ?? name, name];
          }),
        ),
      (error: unknown) => setFailure(describe(error)),
    );
  }, [type]);

  if (!data || !values)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );

  const set = (key: string, value: unknown) =>
    setValues((current) => ({ ...current, [key]: value }));
  const choices: [string, string][] =
    type === "ppp"
      ? data.serial.map(({ port, descr }) => [
          port,
          descr ? `${port}  (${descr})` : port,
        ])
      : data.ports.map(({ port, mac }) => [
          port,
          mac ? `${port} (${mac})` : port,
        ]);
  const ports = items(values.ports).filter((port) =>
    choices.some(([choice]) => choice === port),
  );
  const at = (key: string, index: number, fallback: string) =>
    items(values[key])[index] ?? fallback;
  const setAt = (key: string, index: number, value: string) => {
    const list = ports.map((_, i) =>
      at(key, i, PORT_FIELDS.find(([name]) => name === key)?.[1] ?? ""),
    );
    list[index] = value;
    set(key, list);
  };

  const chooseCountry = async (country: string) => {
    setChosen({ country, provider: "", plan: "" });
    setPlans(undefined);
    setProviders(await lines({ country }));
  };
  const chooseProvider = async (provider: string) => {
    setChosen((current) => ({ ...current, provider, plan: "" }));
    const found = await lines({ country: chosen.country, provider });
    setPlans([
      ["", ""],
      ...found
        .filter((line) => line !== "")
        .map((line): [string, string] => {
          const [name = "", apn = ""] = line.split(":");
          return [apn, `${name} - ${apn}`];
        }),
    ]);
  };
  const choosePlan = async (plan: string) => {
    setChosen((current) => ({ ...current, plan }));
    const xml = new DOMParser().parseFromString(
      await form(PROVIDERS, {
        country: chosen.country,
        provider: chosen.provider,
        plan,
      }),
      "application/xml",
    );
    const value = (tag: string) =>
      xml.getElementsByTagName(tag)[0]?.firstChild?.nodeValue ?? "";
    const apn = value("apn");
    setValues((current) => ({
      ...current,
      username: value("username"),
      password: value("password"),
      phone: apn === "CDMA" ? "#777" : "*99#",
      apn: apn === "CDMA" ? "" : apn,
    }));
  };

  const save = async () => {
    setBusy(true);
    setFailure(undefined);
    const body: Record<string, unknown> = { type };
    for (const key of TEXT_FIELDS) body[key] = text(values[key]);
    for (const key of CHECKBOXES) if (checked(values[key])) body[key] = "on";
    if (ports.length > 0) body.ports = ports;
    for (const [key, fallback] of PORT_FIELDS)
      if (ports.length > 0)
        body[key] = ports.map((_, i) => at(key, i, fallback));
    if (type === "ppp" && countries.length > 0) {
      body.country = chosen.country || countries[0]?.[0];
      if (providers) body.provider_list = chosen.provider || providers[0];
      if (plans) body.providerplan = chosen.plan;
    }
    body.ptpid = text(values.ptpid);
    if (id !== undefined) body.id = String(id);
    body.Submit = "Save";
    try {
      const answer = await call<Answer>("POST", EDIT, body);
      if (answer.result === "failed") setErrors(answer.input_errors);
      // Saved, but the link wasn't reconfigured: stay, and say which step failed.
      else if (answer.failed_steps?.length) setFailedSteps(answer.failed_steps);
      else navigate(LIST_PAGE);
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };

  const field = (key: string, label: string, help?: string, kind = "text") => (
    <Row title={label}>
      <TextField
        size="small"
        type={kind}
        label={label}
        value={text(values[key])}
        onChange={(event) => set(key, event.target.value)}
        helperText={help}
        slotProps={{ formHelperText: { sx: WRAP_HELP } }}
        autoComplete={kind === "password" ? "new-password" : undefined}
      />
    </Row>
  );
  const box = (key: string, label: string, caption: string) => (
    <Row title={label}>
      <FormControlLabel
        control={
          <Checkbox
            checked={checked(values[key])}
            onChange={(event) => set(key, event.target.checked)}
          />
        }
        label={caption}
      />
    </Row>
  );

  return (
    <Stack spacing={2}>
      {errors && <InputErrors errors={errors} />}
      <FailedSteps steps={failedSteps} />
      {failure && <Alert severity="error">{failure}</Alert>}
      {busy && <LinearProgress />}
      <Paper variant="outlined">
        <Table sx={STACKED_TABLE} size="small">
          <TableHead sx={STACKED_HEAD}>
            <TableRow sx={STACKED_ROW}>
              <TableCell sx={STACKED_CELL} colSpan={2}>
                <strong>{t("PPPs configuration")}</strong>
              </TableCell>
            </TableRow>
          </TableHead>
          <TableBody sx={STACKED_BODY}>
            <Row title={t("Link Type")}>
              <Select
                label={t("Link Type")}
                value={type}
                options={data.types}
                onChange={([next]) => {
                  set("type", next ?? "");
                  setProviders(undefined);
                  setPlans(undefined);
                }}
              />
            </Row>
            <Row title={t("Link interface(s)")}>
              <Select
                label={t("Link interface(s)")}
                value={ports}
                options={choices}
                multiple
                onChange={(next) => set("ports", next)}
              />
              <Box sx={{ mt: 1 }}>
                {t(
                  "Select at least two interfaces for Multilink (MLPPP) connections.",
                )}
              </Box>
            </Row>
            {field(
              "descr",
              t("Description"),
              t(
                'You may enter a description here for your reference. Description will appear in the "Interfaces Assign" select lists.',
              ),
            )}
            {type === "ppp" && (
              <Row title={t("Service Provider")}>
                <Stack spacing={2}>
                  <Select
                    label={t("Country:")}
                    value={chosen.country}
                    options={countries}
                    onChange={([next]) => void chooseCountry(next ?? "")}
                  />
                  {providers && (
                    <Select
                      label={t("Provider:")}
                      value={chosen.provider}
                      options={providers.map((name) => [name, name])}
                      onChange={([next]) => void chooseProvider(next ?? "")}
                    />
                  )}
                  {plans && (
                    <Select
                      label={t("Plan:")}
                      value={chosen.plan}
                      options={plans}
                      onChange={([next]) => void choosePlan(next ?? "")}
                    />
                  )}
                  <Box>
                    {t("Select to fill in data for your service provider.")}
                  </Box>
                </Stack>
              </Row>
            )}
            {field("username", t("Username"))}
            {field("password", t("Password"), undefined, "password")}
            {type === "ppp" &&
              field(
                "phone",
                t("Phone Number"),
                t(
                  "Note: Typically *99# for GSM networks and #777 for CDMA networks",
                ),
              )}
            {type === "ppp" && field("apn", t("Access Point Name (APN)"))}
            {type === "pppoe" &&
              field(
                "provider",
                t("Service name"),
                t(
                  "This field can usually be left empty unless specified by the provider.",
                ),
              )}
            {type === "pppoe" &&
              field(
                "hostuniq",
                t("Host-Uniq"),
                t(
                  "This field can usually be left empty unless specified by the provider.",
                ),
              )}
            {type !== "ppp" &&
              ports.flatMap((port, index) => [
                <TableRow key={`localip-${port}`}>
                  <TableCell>{`${t("Local IP")} (${port})`}</TableCell>
                  <TableCell>
                    <Stack direction="row" spacing={1}>
                      <TextField
                        size="small"
                        label={`${t("Local IP")} ${port}`}
                        value={at("localip", index, "")}
                        onChange={(event) =>
                          setAt("localip", index, event.target.value)
                        }
                      />
                      <Select
                        label={`${t("Subnet")} ${port}`}
                        value={at("subnet", index, "0")}
                        options={BITS}
                        onChange={([next]) =>
                          setAt("subnet", index, next ?? "")
                        }
                      />
                    </Stack>
                  </TableCell>
                </TableRow>,
                <TableRow key={`gateway-${port}`}>
                  <TableCell>{`${t("Remote IP")} (${port})`}</TableCell>
                  <TableCell>
                    <Stack direction="row" spacing={1}>
                      <TextField
                        size="small"
                        label={`${t("Remote IP")} ${port}`}
                        value={at("gateway", index, "")}
                        onChange={(event) =>
                          setAt("gateway", index, event.target.value)
                        }
                      />
                      <Select
                        label={`${t("Remote IP")} ${port} ${t("Subnet")}`}
                        value={at("remotenet", index, "0")}
                        options={BITS}
                        onChange={([next]) =>
                          setAt("remotenet", index, next ?? "")
                        }
                      />
                    </Stack>
                  </TableCell>
                </TableRow>,
              ])}
          </TableBody>
        </Table>
        {!advanced && (
          <Box sx={{ p: 2 }}>
            <Button
              size="small"
              variant="outlined"
              onClick={() => setAdvanced(true)}
            >
              {t("Show advanced options")}
            </Button>
          </Box>
        )}
        {advanced && (
          <Table size="small" sx={STACKED_TABLE}>
            <TableHead sx={STACKED_HEAD}>
              <TableRow sx={STACKED_ROW}>
                <TableCell sx={STACKED_CELL} colSpan={2}>
                  {t("Advanced Options")}
                </TableCell>
              </TableRow>
            </TableHead>
            <TableBody sx={STACKED_BODY}>
              {type === "ppp" && (
                <>
                  {field("apnum", t("APN number (optional)"))}
                  {field("simpin", t("SIM PIN"))}
                  {field("pin-wait", t("SIM PIN wait"))}
                  {field("initstr", t("Init String"))}
                  {field("connect-timeout", t("Connection Timeout"))}
                </>
              )}
              {box(
                "ondemand",
                t("Dial On Demand"),
                t("Enable Dial-on-Demand mode"),
              )}
              {field("idletimeout", t("Idle Timeout"))}
              {box(
                "vjcomp",
                t("Compression"),
                t("Disable vjcomp(compression) (auto-negotiated by default)."),
              )}
              {box(
                "tcpmssfix",
                t("TCPmssFix"),
                t("Disable tcpmssfix (enabled by default)."),
              )}
              {box(
                "shortseq",
                t("ShortSeq"),
                t("Disable shortseq (auto-negotiated by default)."),
              )}
              {box(
                "acfcomp",
                t("ACFComp"),
                t(
                  "Disable acfcomp (compression) (auto-negotiated by default).",
                ),
              )}
              {box(
                "protocomp",
                t("ProtoComp"),
                t(
                  "Disable protocomp (compression) (auto-negotiated by default).",
                ),
              )}
              {ports.map((port, index) => (
                <TableRow key={`link-${port}`}>
                  <TableCell>{`${t("Link Parameters")} ( ${port} )`}</TableCell>
                  <TableCell>
                    <Stack direction="row" spacing={1}>
                      {(["bandwidth", "mtu", "mru", "mrru"] as const).map(
                        (key) => (
                          <TextField
                            key={key}
                            size="small"
                            label={`${t(key === "bandwidth" ? "Bandwidth" : key.toUpperCase())} ${port}`}
                            value={at(key, index, "")}
                            onChange={(event) =>
                              setAt(key, index, event.target.value)
                            }
                          />
                        ),
                      )}
                    </Stack>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
        <ActionBar sx={{ p: 2 }}>
          <Button
            variant="contained"
            disabled={busy}
            onClick={() => void save()}
          >
            {t("Save")}
          </Button>
          <Button variant="outlined" onClick={() => navigate(LIST_PAGE)}>
            {t("Cancel")}
          </Button>
        </ActionBar>
      </Paper>
    </Stack>
  );
}
