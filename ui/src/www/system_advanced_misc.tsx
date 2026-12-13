// www/system_advanced_misc.php: System: Settings: Miscellaneous, over
// /ferrowall/www/system_advanced_misc.php: cryptography and thermal modules (only those
// this system has), power savings, disk and memory, and system sounds, with the fields the
// stock form posts; after a save its message, a refused one PHP's input errors.
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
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

const PAGE = "/ferrowall/www/system_advanced_misc.php";

const MODES = ["powerd_ac_mode", "powerd_battery_mode", "powerd_normal_mode"];
const FLAGS = [
  "powerd_enable",
  "use_swap_file",
  "use_mfs_var",
  "use_mfs_tmp",
  "disablebeep",
];

interface Data {
  pconfig: Record<string, unknown>;
  crypto_modules: Record<string, string>;
  thermal_modules: Record<string, string>;
}

interface Answer {
  result: "saved" | "failed";
  savemsg?: string;
  failed_steps?: string[];
  input_errors?: string[];
}

interface Values {
  text: Record<string, string>;
  flags: Record<string, boolean>;
  crypto: string[];
}

const str = (value: unknown) => (typeof value === "string" ? value : "");

function values(data: Data): Values {
  const p = data.pconfig;
  const text: Record<string, string> = {
    thermal_hardware: str(p.thermal_hardware),
    max_mfs_var: str(p.max_mfs_var),
    max_mfs_tmp: str(p.max_mfs_tmp),
  };
  for (const mode of MODES) text[mode] = str(p[mode]) || "hadp";
  return {
    text,
    flags: Object.fromEntries(FLAGS.map((flag) => [flag, p[flag] === true])),
    crypto: Array.isArray(p.crypto_hardware)
      ? p.crypto_hardware.filter(
          (item): item is string => typeof item === "string",
        )
      : [],
  };
}

function form(current: Values): Record<string, unknown> {
  const body: Record<string, unknown> = { ...current.text };
  for (const flag of FLAGS) if (current.flags[flag]) body[flag] = "yes";
  if (current.crypto.length) body.crypto_hardware = current.crypto;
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

export function SystemAdvancedMisc() {
  const t = useTranslations();
  const [data, setData] = useState<Data>();
  const [current, setCurrent] = useState<Values>();
  // The page, read again after a save.
  const [request, readAgain] = useRequest({ page: PAGE });
  const [busy, setBusy] = useState(false);
  const [answer, setAnswer] = useState<Answer>();
  const [failure, setFailure] = useState<string>();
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
  const modes: [string, string][] = [
    ["hadp", t("Hiadaptive")],
    ["adp", t("Adaptive")],
    ["min", t("Minimum")],
    ["max", t("Maximum")],
  ];
  const percentage = (name: string, label: string) => (
    <TextField
      size="small"
      label={label}
      placeholder="50"
      value={current.text[name] ?? ""}
      onChange={(event) => setText(name, event.target.value)}
    />
  );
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
      <Section title={t("Cryptography settings")}>
        <Row title={t("Hardware acceleration")}>
          <FormControl size="small" sx={{ minWidth: { xs: 0, md: 240 } }}>
            <NativeSelect
              value={current.crypto}
              onChange={(event: ChangeEvent<HTMLSelectElement>) =>
                setCurrent({
                  ...current,
                  crypto: [...event.target.selectedOptions].map(
                    (option) => option.value,
                  ),
                })
              }
              inputProps={{
                "aria-label": t("Hardware acceleration"),
                multiple: true,
              }}
            >
              {Object.entries(data.crypto_modules).map(([name, descr]) => (
                <option key={name} value={name}>
                  {`${descr} (${name})`}
                </option>
              ))}
            </NativeSelect>
            {current.crypto.length === 0 && (
              // The select's own title when nothing is chosen.
              <FormHelperText>{t("None")}</FormHelperText>
            )}
          </FormControl>
        </Row>
      </Section>
      <Section title={t("Thermal Sensors")}>
        <Row title={t("Hardware")}>
          <Select
            label={t("Thermal Sensors")}
            value={current.text.thermal_hardware ?? ""}
            options={[
              ["", t("None/ACPI")],
              ...Object.entries(data.thermal_modules).map(
                ([name, descr]): [string, string] => [
                  name,
                  `${descr} (${name})`,
                ],
              ),
            ]}
            onChange={(value) => setText("thermal_hardware", value)}
          />
        </Row>
      </Section>
      <Section title={t("Power Savings")}>
        <Row title={t("Use PowerD")}>
          {flag("powerd_enable", t("Use PowerD"))}
        </Row>
        <Row title={t("On AC Power Mode")}>
          <Select
            label={t("On AC Power Mode")}
            value={current.text.powerd_ac_mode ?? "hadp"}
            options={modes}
            onChange={(value) => setText("powerd_ac_mode", value)}
          />
        </Row>
        <Row title={t("On Battery Power Mode")}>
          <Select
            label={t("On Battery Power Mode")}
            value={current.text.powerd_battery_mode ?? "hadp"}
            options={modes}
            onChange={(value) => setText("powerd_battery_mode", value)}
          />
        </Row>
        <Row title={t("On Normal Power Mode")}>
          <Select
            label={t("On Normal Power Mode")}
            value={current.text.powerd_normal_mode ?? "hadp"}
            options={modes}
            onChange={(value) => setText("powerd_normal_mode", value)}
          />
        </Row>
      </Section>
      <Section title={t("Disk / Memory Settings (reboot to apply changes)")}>
        <Row title={t("Swap file")}>
          {flag("use_swap_file", t("Add a 2 GB swap file to the system"))}
        </Row>
        <Row title={t("/var/log RAM disk")}>
          {flag("use_mfs_var", t("Use memory file system for /var/log"))}
        </Row>
        <Row title={t("/var/log RAM usage")}>
          {percentage("max_mfs_var", t("/var/log RAM usage"))}
        </Row>
        <Row title={t("/tmp RAM disk")}>
          {flag("use_mfs_tmp", t("Use memory file system for /tmp"))}
        </Row>
        <Row title={t("/tmp RAM usage")}>
          {percentage("max_mfs_tmp", t("/tmp RAM usage"))}
        </Row>
      </Section>
      <Section title={t("System Sounds")}>
        <Row title={t("Startup/Shutdown Sound")}>
          {flag("disablebeep", t("Disable the startup/shutdown beep"))}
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
    </Stack>
  );
}
