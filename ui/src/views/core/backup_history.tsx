// views/OPNsense/Core/backup_history.volt: System: Configuration: History. The backups of
// the chosen host (only "This Firewall" without OPNcentral) in two lists, the second
// following the first as the view moves it, the changes between them as diff prints them,
// coloured by line, and the first one reverted to, removed (both this firewall only, each
// confirmed) or downloaded. The view lists backups only when there are two or more.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControl from "@mui/material/FormControl";
import IconButton from "@mui/material/IconButton";
import InputLabel from "@mui/material/InputLabel";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import DeleteIcon from "@mui/icons-material/Delete";
import DownloadIcon from "@mui/icons-material/Download";
import LoginIcon from "@mui/icons-material/Login";
import {
  useCallback,
  useEffect,
  useId,
  useState,
  type ChangeEvent,
} from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { decodeEntities } from "../../html";
import { useTranslations } from "../../i18n";
import { keyer } from "../../unique";
import { useLocation } from "../../navigation";

const API = "/api/core/backup/";
const PAGE = "/ui/core/backup/history/";

interface Provider {
  description: string;
}

interface Backup {
  id: string;
  time_iso: string;
  username: string;
  description: string;
}

type LineKind = "plus" | "minus" | "at" | "default";

/** The view's colour for a diff line, by its first character. */
function kindOf(line: string): LineKind {
  switch (line[0]) {
    case "+":
      return "plus";
    case "-":
      return "minus";
    case "@":
      return "at";
    default:
      return "default";
  }
}

const COLOURS: Record<LineKind, string> = {
  plus: "#3bbb33",
  minus: "#c13928",
  at: "#3bb9c3",
  default: "text.primary",
};

function label(backup: Backup): string {
  return `${backup.time_iso} ${backup.username} — ${backup.description}`;
}

function Choice({
  name,
  value,
  backups,
  onChange,
}: {
  name: string;
  value: string;
  backups: Backup[];
  onChange: (value: string) => void;
}) {
  const id = useId();
  return (
    <FormControl size="small" sx={{ minWidth: 320, flex: 1 }}>
      <InputLabel shrink htmlFor={id}>
        {name}
      </InputLabel>
      <NativeSelect
        value={value}
        onChange={(event: ChangeEvent<HTMLSelectElement>) =>
          onChange(event.target.value)
        }
        input={<OutlinedInput label={name} notched />}
        inputProps={{ id }}
      >
        {backups.map((backup) => (
          <option key={backup.id} value={backup.id}>
            {label(backup)}
          </option>
        ))}
      </NativeSelect>
    </FormControl>
  );
}

type Asking = { kind: "revert" | "remove"; backup: Backup };

export function CoreBackupHistory() {
  const t = useTranslations();
  const { pathname } = useLocation();
  const selected = pathname.startsWith(PAGE) ? pathname.slice(PAGE.length) : "";
  const [providers, setProviders] = useState<Record<string, Provider>>({});
  const [provider, setProvider] = useState(selected || "this");
  const [backups, setBackups] = useState<Backup[]>();
  const [first, setFirst] = useState("");
  const [second, setSecond] = useState("");
  const [diff, setDiff] = useState<{ key: string; lines: string[] }>();
  const [asking, setAsking] = useState<Asking>();
  const [failure, setFailure] = useState<string>();

  /** The view's `#backups1` change: the second list moves to the one after it. */
  const choose = useCallback((list: Backup[], id: string) => {
    setFirst(id);
    const at = list.findIndex((backup) => backup.id === id);
    setSecond(list[at + 1]?.id ?? id);
  }, []);

  const load = useCallback(() => {
    call<{ items?: Backup[] }>("GET", `${API}backups/${provider}`).then(
      (data) => {
        const items = data.items ?? [];
        const listed = items.length > 1 ? items : [];
        setBackups(listed);
        choose(listed, listed[0]?.id ?? "");
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, [provider, choose]);

  useEffect(() => {
    call<{ items?: Record<string, Provider> }>("GET", `${API}providers`).then(
      (data) => setProviders(data.items ?? {}),
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);
  useEffect(load, [load]);
  // The diff shown is the one fetched for the backups chosen now.
  const comparing = first && second ? `${provider}/${first}/${second}` : "";
  useEffect(() => {
    if (!comparing) return;
    call<{ items?: string[] }>("GET", `${API}diff/${comparing}`).then(
      (data) => {
        const items = data.items ?? [];
        setDiff({ key: comparing, lines: items.length > 1 ? items : [] });
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, [comparing]);
  const lines = diff?.key === comparing ? diff.lines : [];
  // A diff's line is keyed by its text, a repeat by its place among the repeats.
  const lineKey = keyer();

  const chosen = backups?.find((backup) => backup.id === first);
  const local = provider === "this";
  const confirm = () => {
    if (!asking) return;
    const action = asking.kind === "revert" ? "revert_backup" : "delete_backup";
    call("POST", `${API}${action}/${asking.backup.id}`, {}).then(
      () => {
        setAsking(undefined);
        if (asking.kind === "revert") {
          load();
        } else {
          const rest = (backups ?? []).filter(
            (backup) => backup.id !== asking.backup.id,
          );
          setBackups(rest);
          choose(rest, rest[0]?.id ?? "");
        }
      },
      (error: unknown) => {
        setAsking(undefined);
        setFailure(describe(error));
      },
    );
  };
  const changesId = useId();

  return (
    <Stack spacing={2}>
      {failure && <Alert severity="error">{failure}</Alert>}
      {Object.keys(providers).length > 1 && (
        <FormControl size="small" sx={{ maxWidth: 320 }}>
          <InputLabel shrink htmlFor={`${changesId}-host`}>
            {t("Host")}
          </InputLabel>
          <NativeSelect
            value={provider}
            onChange={(event: ChangeEvent<HTMLSelectElement>) =>
              setProvider(event.target.value)
            }
            input={<OutlinedInput label={t("Host")} notched />}
            inputProps={{ id: `${changesId}-host` }}
          >
            {Object.entries(providers).map(([key, found]) => (
              <option key={key} value={key}>
                {found.description}
              </option>
            ))}
          </NativeSelect>
        </FormControl>
      )}
      <Paper sx={{ p: 2 }}>
        <Stack spacing={1}>
          <Box sx={{ fontWeight: "bold" }}>{t("Backups (compare)")}</Box>
          <Stack direction={{ xs: "column", md: "row" }} spacing={1}>
            <Choice
              name={t("Backup")}
              value={first}
              backups={backups ?? []}
              onChange={(id) => choose(backups ?? [], id)}
            />
            <Choice
              name={t("Compare with")}
              value={second}
              backups={backups ?? []}
              onChange={setSecond}
            />
          </Stack>
          <Stack direction="row">
            {local && (
              <>
                <IconButton
                  size="small"
                  title={t("Revert to this configuration")}
                  aria-label={t("Revert to this configuration")}
                  disabled={!chosen}
                  onClick={() =>
                    chosen && setAsking({ kind: "revert", backup: chosen })
                  }
                >
                  <LoginIcon fontSize="small" />
                </IconButton>
                <IconButton
                  size="small"
                  title={t("Remove this backup")}
                  aria-label={t("Remove this backup")}
                  disabled={!chosen}
                  onClick={() =>
                    chosen && setAsking({ kind: "remove", backup: chosen })
                  }
                >
                  <DeleteIcon fontSize="small" />
                </IconButton>
              </>
            )}
            <IconButton
              size="small"
              title={t("Download this backup")}
              aria-label={t("Download this backup")}
              disabled={!chosen}
              onClick={() => {
                if (chosen)
                  window.location.assign(
                    `${API}download/${provider}/${chosen.id}`,
                  );
              }}
            >
              <DownloadIcon fontSize="small" />
            </IconButton>
          </Stack>
        </Stack>
      </Paper>
      <Paper>
        <Table size="small" aria-labelledby={changesId}>
          <TableHead>
            <TableRow>
              <TableCell id={changesId}>
                {t("Changes between selected versions")}
              </TableCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {lines.map((line) => {
              const kind = kindOf(line);
              return (
                <TableRow key={lineKey(line)}>
                  <TableCell
                    data-kind={kind}
                    sx={{
                      color: COLOURS[kind],
                      whiteSpace: "pre-wrap",
                      fontFamily: "monospace",
                      wordBreak: "break-all",
                      border: "none",
                      py: 0,
                    }}
                  >
                    {/* The API's escaping undone, then the controller's own
                        (htmlspecialchars), as the view's `.html(item).text()` does. */}
                    {decodeEntities(decodeEntities(line))}
                  </TableCell>
                </TableRow>
              );
            })}
            {backups?.length === 0 && (
              <TableRow>
                <TableCell>{t("No backups available")}</TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </Paper>
      {asking && (
        <Dialog open onClose={() => setAsking(undefined)}>
          <DialogTitle>{t("Confirmation required")}</DialogTitle>
          <DialogContent>
            {asking.kind === "revert"
              ? t("Restore from Configuration Backup")
              : t("Remove Configuration Backup")}
            <br />
            {label(asking.backup)}
          </DialogContent>
          <DialogActions>
            <Button onClick={() => setAsking(undefined)}>{t("No")}</Button>
            <Button color="warning" onClick={confirm}>
              {t("Yes")}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </Stack>
  );
}
