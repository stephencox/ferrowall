// www/diag_backup.php: System: Configuration: Backups, over /ferrowall/www/diag_backup.php.
// The page's sections in its order: the history's revision count (with the space it uses),
// the download (without RRD data unless asked, encrypted with a confirmed password), the
// restore (all or some areas, the file read here and posted with the form; choosing areas
// warns once and stops the history flush, as the view's script does), and each backup
// provider's settings with its "Setup/Test". After a POST, the page's message or its
// input errors.
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControlLabel from "@mui/material/FormControlLabel";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import {
  useCallback,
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
import { keyer } from "../unique";
import { InputErrors } from "./InputErrors";

const PAGE = "/ferrowall/www/diag_backup.php";

interface Field {
  name: string;
  type: string;
  label: string;
  help: string;
  value: unknown;
  /** A dropdown's choices (26.7.10), as value and label. */
  options?: [string, string][];
}

interface Provider {
  id: string;
  name: string;
  fields: Field[];
}

interface Data {
  pconfig: Record<string, unknown>;
  areas: { id: string; name: string }[];
  providers: Provider[];
  space_used: string | null;
}

interface Answer {
  result: "saved" | "failed" | "download";
  savemsg?: string;
  input_messages?: string;
  input_errors?: string[];
  name?: string;
  content?: string;
}

const str = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

/** A form's checkboxes as the stock form posts them: `on` when ticked, absent otherwise. */
function ticked(flags: Record<string, boolean>): Record<string, string> {
  return Object.fromEntries(
    Object.entries(flags)
      .filter(([, on]) => on)
      .map(([name]) => [name, "on"]),
  );
}

/** The download, saved by the browser under the page's name. */
function save(name: string, content: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(
    new Blob([content], { type: "application/octet-stream" }),
  );
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}

const ASSIGNMENTS = '<a href="/ui/interfaces/assignment">';

/** A message the page prints as HTML, drawn as text: its `<br>` as line breaks and the
 * assignments link a mismatched restore names as a link. Nothing else in it is markup (a
 * provider's file names among it). */
function message(text: string): ReactNode {
  const lineKey = keyer();
  return text.split("<br>").map((line, at) => {
    const link = line.indexOf(ASSIGNMENTS);
    const end = line.indexOf("</a>", link);
    return (
      <span key={lineKey(line)}>
        {at > 0 && <br />}
        {link >= 0 && end > link ? (
          <>
            {line.slice(0, link)}
            <a href="/ui/interfaces/assignment">
              {line.slice(link + ASSIGNMENTS.length, end)}
            </a>
            {line.slice(end + "</a>".length)}
          </>
        ) : (
          line
        )}
      </span>
    );
  });
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Paper sx={{ p: 2 }}>
      <Stack spacing={1}>
        <Typography variant="h6" component="h2">
          {title}
        </Typography>
        {children}
      </Stack>
    </Paper>
  );
}

function Flag({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <FormControlLabel
      label={label}
      control={
        <Checkbox
          checked={checked}
          onChange={(event) => onChange(event.target.checked)}
        />
      }
    />
  );
}

function ProviderField({
  field,
  value,
  onChange,
}: {
  field: Field;
  value: string | boolean;
  onChange: (value: string | boolean) => void;
}) {
  const t = useTranslations();
  const [shown, setShown] = useState(field.type !== "passwordarea");
  switch (field.type) {
    case "checkbox":
      return (
        <Flag
          label={field.label}
          checked={value === true}
          onChange={onChange}
        />
      );
    case "file":
      return (
        <TextField
          type="file"
          label={field.label}
          helperText={field.help}
          slotProps={{ inputLabel: { shrink: true } }}
          onChange={(event: ChangeEvent<HTMLInputElement>) => {
            const file = event.target.files?.[0];
            if (file) void file.text().then(onChange);
          }}
        />
      );
    case "dropdown":
      return (
        <TextField
          select
          label={field.label}
          helperText={field.help}
          value={str(value)}
          onChange={(event) => onChange(event.target.value)}
          slotProps={{ select: { native: true } }}
        >
          {(field.options ?? []).map(([choice, label]) => (
            <option key={choice} value={choice}>
              {label}
            </option>
          ))}
        </TextField>
      );
    case "passwordarea":
    case "textarea":
      return shown ? (
        <TextField
          multiline
          rows={10}
          label={field.label}
          helperText={field.help}
          value={str(value)}
          onChange={(event) => onChange(event.target.value)}
        />
      ) : (
        <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
          <Typography>{field.label}</Typography>
          <Button variant="outlined" onClick={() => setShown(true)}>
            {t("Click to edit")}
          </Button>
        </Stack>
      );
    default:
      return (
        <TextField
          type={field.type === "password" ? "password" : "text"}
          autoComplete={field.type === "password" ? "new-password" : undefined}
          label={field.label}
          helperText={field.help}
          value={str(value)}
          onChange={(event) => onChange(event.target.value)}
        />
      );
  }
}

export function DiagBackup() {
  const t = useTranslations();
  const areasId = useId();
  const [data, setData] = useState<Data>();
  const [failure, setFailure] = useState<string>();
  const [answer, setAnswer] = useState<Answer>();
  const [count, setCount] = useState("");
  const [download, setDownload] = useState({
    donotbackuprrd: true,
    encrypt: false,
  });
  const [passwords, setPasswords] = useState({
    password: "",
    confirmation: "",
  });
  const [areas, setAreas] = useState<string[]>([]);
  const [warning, setWarning] = useState(false);
  const [warned, setWarned] = useState(false);
  const [file, setFile] = useState<{ name: string; content: string }>();
  const [restoring, setRestoring] = useState({
    rebootafterrestore: true,
    keepconsole: true,
    flush_history: true,
    decrypt: false,
  });
  const [decryptPassword, setDecryptPassword] = useState("");
  const [settings, setSettings] = useState<Record<string, string | boolean>>(
    {},
  );
  const [busy, setBusy] = useState(false);

  const load = useCallback(
    () =>
      call<Data>("GET", PAGE).then(
        (found) => {
          setData(found);
          setCount(str(found.pconfig.backupcount));
          setRestoring({
            rebootafterrestore: found.pconfig.rebootafterrestore === true,
            keepconsole: found.pconfig.keepconsole === true,
            flush_history: found.pconfig.flush_history === true,
            decrypt: found.pconfig.decrypt === true,
          });
          const values: Record<string, string | boolean> = {};
          for (const provider of found.providers)
            for (const field of provider.fields) {
              const id = `${provider.id}_${field.name}`;
              const value = found.pconfig[id];
              values[id] =
                field.type === "checkbox" ? Boolean(value) : str(value);
            }
          setSettings(values);
        },
        (error: unknown) => setFailure(describe(error)),
      ),
    [],
  );
  useEffect(() => {
    void load();
  }, [load]);

  const send = async (form: Record<string, unknown>) => {
    setBusy(true);
    try {
      const saved = await call<Answer>("POST", PAGE, form);
      if (saved.result === "download") {
        save(saved.name ?? "config.xml", saved.content ?? "");
        setAnswer(undefined);
      } else {
        setAnswer(saved);
        void load();
      }
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };

  /** The view's `#restorearea` change: no flush with areas chosen, and a warning once. */
  const chooseAreas = (chosen: string[]) => {
    setAreas(chosen);
    setRestoring((current) => ({
      ...current,
      flush_history: chosen.length === 0,
    }));
    if (chosen.length === 0) setWarned(false);
    else if (!warned) {
      setWarned(true);
      setWarning(true);
    }
  };

  if (!data)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  return (
    <Stack spacing={2}>
      {failure && <Alert severity="error">{failure}</Alert>}
      {answer?.result === "saved" && answer.savemsg && (
        <Alert severity="info">{message(answer.savemsg)}</Alert>
      )}
      {answer?.input_messages && (
        <Alert severity="info">{message(answer.input_messages)}</Alert>
      )}
      {answer?.input_errors && answer.input_errors.length > 0 && (
        <InputErrors errors={answer.input_errors} />
      )}
      {busy && <LinearProgress />}
      <Section title={t("Backup Count")}>
        <TextField
          label={t("Backup Count")}
          value={count}
          onChange={(event) => setCount(event.target.value)}
          helperText={t(
            "Enter the number of older configurations to keep in the local backup cache.",
          )}
          sx={{ maxWidth: 320 }}
        />
        <Typography variant="body2">
          {t(
            "Be aware of how much space is consumed by backups before adjusting this value.",
          )}
          {data.space_used !== null &&
            ` ${t("Current space used:")} ${data.space_used}`}
        </Typography>
        <ActionBar>
          <Button
            variant="contained"
            onClick={() => void send({ backupcount: count, save: "Save" })}
          >
            {t("Save")}
          </Button>
        </ActionBar>
      </Section>
      <Section title={t("Download")}>
        <Flag
          label={t("Do not backup RRD data.")}
          checked={download.donotbackuprrd}
          onChange={(on) => setDownload({ ...download, donotbackuprrd: on })}
        />
        <Flag
          label={t("Encrypt this configuration file.")}
          checked={download.encrypt}
          onChange={(on) => setDownload({ ...download, encrypt: on })}
        />
        {download.encrypt && (
          <Stack direction={{ xs: "column", md: "row" }} spacing={1}>
            <TextField
              type="password"
              label={t("Password")}
              value={passwords.password}
              onChange={(event) =>
                setPasswords({ ...passwords, password: event.target.value })
              }
            />
            <TextField
              type="password"
              label={t("Confirmation")}
              value={passwords.confirmation}
              onChange={(event) =>
                setPasswords({ ...passwords, confirmation: event.target.value })
              }
            />
          </Stack>
        )}
        <div>
          <Button
            variant="contained"
            onClick={() =>
              void send({
                ...ticked(download),
                ...(download.encrypt
                  ? {
                      encrypt_password: passwords.password,
                      encrypt_passconf: passwords.confirmation,
                    }
                  : {}),
                download: t("Download configuration"),
              })
            }
          >
            {t("Download configuration")}
          </Button>
        </div>
        <Typography variant="body2">
          {t(
            "Click this button to download the system configuration in XML format.",
          )}
        </Typography>
      </Section>
      <Section title={t("Restore")}>
        <label htmlFor={areasId}>{t("Restore areas:")}</label>
        {/* bootstrap-select's button: the title, or the areas chosen. */}
        <Typography variant="body2">
          {areas.length === 0
            ? t("All (recommended)")
            : data.areas
                .filter((area) => areas.includes(area.id))
                .map((area) => area.name)
                .join(", ")}
        </Typography>
        <select
          id={areasId}
          multiple
          size={5}
          title={t("All (recommended)")}
          value={areas}
          onChange={(event) =>
            chooseAreas(
              Array.from(
                event.target.selectedOptions,
                (option) => option.value,
              ),
            )
          }
        >
          {data.areas.map((area) => (
            <option key={area.id} value={area.id}>
              {area.name}
            </option>
          ))}
        </select>
        <TextField
          type="file"
          label={t("Configuration file")}
          slotProps={{ inputLabel: { shrink: true } }}
          onChange={(event: ChangeEvent<HTMLInputElement>) => {
            const chosen = event.target.files?.[0];
            if (chosen)
              void chosen
                .text()
                .then((content) => setFile({ name: chosen.name, content }));
          }}
          sx={{ maxWidth: 480 }}
        />
        <Flag
          label={t("Reboot after a successful restore.")}
          checked={restoring.rebootafterrestore}
          onChange={(on) =>
            setRestoring({ ...restoring, rebootafterrestore: on })
          }
        />
        <Flag
          label={t("Exclude console settings from import.")}
          checked={restoring.keepconsole}
          onChange={(on) => setRestoring({ ...restoring, keepconsole: on })}
        />
        <Flag
          label={t("Flush (full) local configuration history.")}
          checked={restoring.flush_history}
          onChange={(on) => setRestoring({ ...restoring, flush_history: on })}
        />
        <Flag
          label={t("Configuration file is encrypted.")}
          checked={restoring.decrypt}
          onChange={(on) => setRestoring({ ...restoring, decrypt: on })}
        />
        {restoring.decrypt && (
          <TextField
            type="password"
            label={t("Password")}
            value={decryptPassword}
            onChange={(event) => setDecryptPassword(event.target.value)}
            sx={{ maxWidth: 320 }}
          />
        )}
        <div>
          <Button
            variant="contained"
            onClick={() =>
              void send({
                ...ticked(restoring),
                ...(restoring.decrypt
                  ? { decrypt_password: decryptPassword }
                  : {}),
                restorearea: areas,
                ...(file
                  ? { conffile: file.content, conffile_name: file.name }
                  : {}),
                restore: t("Restore configuration"),
              })
            }
          >
            {t("Restore configuration")}
          </Button>
        </div>
        <Typography variant="body2">
          {t(
            "Open a configuration XML file and click the button above to restore the configuration.",
          )}
        </Typography>
      </Section>
      {data.providers.map((provider) => (
        <Section key={provider.id} title={provider.name}>
          {provider.fields.map((field) => {
            const id = `${provider.id}_${field.name}`;
            return (
              <ProviderField
                key={id}
                field={field}
                value={settings[id] ?? ""}
                onChange={(value) => setSettings({ ...settings, [id]: value })}
              />
            );
          })}
          <div>
            <Button
              variant="contained"
              onClick={() => {
                const form: Record<string, unknown> = {
                  [`setup_${provider.id}`]: "yes",
                };
                for (const field of provider.fields) {
                  const id = `${provider.id}_${field.name}`;
                  const value = settings[id];
                  if (field.type === "checkbox") {
                    if (value === true) form[id] = "on";
                  } else form[id] = value ?? "";
                }
                void send(form);
              }}
            >
              {t("Setup/Test %s").replace("%s", provider.name)}
            </Button>
          </div>
        </Section>
      ))}
      <Dialog open={warning}>
        <DialogTitle>{t("Warning!")}</DialogTitle>
        <DialogContent>
          {t(
            "Selecting specific restore areas during a configuration import may cause loss of configuration integrity due to external references not being restored. It is recommended to keep this set to the default unless you know what you are doing.",
          )}
        </DialogContent>
        <DialogActions>
          <Button
            onClick={() => {
              setWarning(false);
              chooseAreas([]);
            }}
          >
            {t("Use the default")}
          </Button>
          <Button color="warning" onClick={() => setWarning(false)}>
            {t("I know what I am doing")}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
