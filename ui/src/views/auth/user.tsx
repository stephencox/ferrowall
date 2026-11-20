// views/OPNsense/Auth/user.volt: System: Access: Users. The users grid over the `dialogUser`
// form, with the page's name formatter (admins red, disabled grey, a warning for a shell
// that isn't active), its commands (the user's certificates, a new API key downloaded as a
// file), CSV import and export, and the OTP seed shown only on request with its QR code;
// and the API keys grid.
import ConfirmationNumberIcon from "@mui/icons-material/ConfirmationNumber";
import FileUploadIcon from "@mui/icons-material/FileUpload";
import PersonIcon from "@mui/icons-material/Person";
import SettingsIcon from "@mui/icons-material/Settings";
import TableChartIcon from "@mui/icons-material/TableChart";
import VerifiedIcon from "@mui/icons-material/Verified";
import WarningIcon from "@mui/icons-material/Warning";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import TextField from "@mui/material/TextField";
import Tooltip from "@mui/material/Tooltip";
import Typography from "@mui/material/Typography";
import { useId, useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import type { FieldRenderer } from "../../forms/FormBody";
import type { FormGrid } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row } from "../../grid/search";
import { decodeEntities } from "../../html";
import { useTranslations } from "../../i18n";
import { navigate } from "../../navigation";
import { qrModules } from "../../qr";

const API = "/api/auth/user/";

/** The API keys grid's own columns, as the view's table declares them. */
function apiKeyGrid(t: (text: string) => string): FormGrid {
  const column = (id: string, label: string, visible = "true") => ({
    "column-id": id,
    label,
    type: "string",
    visible,
    sortable: "true",
    identifier: id === "id" ? "true" : "false",
  });
  return {
    edit_dialog_id: "",
    table_id: "grid-apikey",
    fields: [
      column("id", t("ID"), "false"),
      column("username", t("Username")),
      column("key", t("Api key")),
    ],
  };
}

/** `download_content()`: `text` saved by the browser as `name`. */
function download(text: string, name: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(
    new Blob([text], { type: "text/plain;charset=utf8" }),
  );
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}

/** The QR code `jquery.qrcode` draws: four modules of margin around the code. */
function QrCode({ text, label }: { text: string; label: string }) {
  const modules = qrModules(text);
  const size = modules.length + 8;
  return (
    <svg
      role="img"
      aria-label={label}
      viewBox={`0 0 ${size} ${size}`}
      width={256}
      height={256}
      shapeRendering="crispEdges"
    >
      <rect width={size} height={size} fill="#ffffff" />
      {modules.flatMap((line, row) =>
        line.map((dark, col) =>
          dark ? (
            <rect
              key={`${row}-${col}`}
              x={col + 4}
              y={row + 4}
              width={1}
              height={1}
              fill="#000000"
            />
          ) : null,
        ),
      )}
    </svg>
  );
}

function lookup(data: unknown, path: string): unknown {
  let node: unknown = data;
  for (const step of path.split(".")) {
    node =
      node && typeof node === "object"
        ? (node as Record<string, unknown>)[step]
        : undefined;
  }
  return node;
}

/** The OTP seed: hidden behind "show", then the seed, a new one on request, and its QR code. */
const OtpSeed: FieldRenderer = ({ field, value, model, onChange }) => (
  <OtpSeedField
    label={field.label ?? ""}
    seed={typeof value === "string" ? value : ""}
    name={
      typeof model.values["user.name"] === "string"
        ? model.values["user.name"]
        : ""
    }
    uri={decodeEntities(
      typeof lookup(model.data, "user.otp_uri") === "string"
        ? (lookup(model.data, "user.otp_uri") as string)
        : "",
    )}
    onSeed={(seed) => onChange(field.id, seed)}
  />
);

function OtpSeedField({
  label,
  seed,
  name,
  uri,
  onSeed,
}: {
  label: string;
  seed: string;
  name: string;
  uri: string;
  onSeed: (seed: string) => void;
}) {
  const t = useTranslations();
  const [shown, setShown] = useState(false);
  const [fresh, setFresh] = useState<string>();
  const [failure, setFailure] = useState<string>();
  const renew = async () => {
    try {
      const found = await call<{ seed?: string; otp_uri_template?: string }>(
        "GET",
        `${API}new_otp_seed`,
      );
      if (!found.seed) return;
      onSeed(found.seed);
      setFresh(
        decodeEntities(found.otp_uri_template ?? "").replace("|USER|", name),
      );
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };
  const code = fresh ?? uri;
  return (
    <Stack spacing={1}>
      <Typography variant="body2">{label}</Typography>
      {!shown ? (
        <Box>
          <Button variant="contained" onClick={() => setShown(true)}>
            {t("show")}
          </Button>
        </Box>
      ) : (
        <>
          <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
            <TextField
              size="small"
              value={seed}
              onChange={(event) => onSeed(event.target.value)}
              slotProps={{ htmlInput: { "aria-label": label } }}
              sx={{ width: 290 }}
            />
            <Tooltip title={t("new")}>
              <IconButton aria-label={t("new")} onClick={() => void renew()}>
                <SettingsIcon />
              </IconButton>
            </Tooltip>
          </Stack>
          {code && <QrCode text={code} label={t("OTP QR code")} />}
        </>
      )}
      {failure && <Alert severity="error">{failure}</Alert>}
    </Stack>
  );
}

/** `SimpleFileUploadDlg`: a CSV file sent as `payload`, and what the import found. */
function ImportDialog({
  open,
  onClose,
  onDone,
}: {
  open: boolean;
  onClose: () => void;
  onDone: () => void;
}) {
  const t = useTranslations();
  const titleId = useId();
  const inputId = useId();
  const [content, setContent] = useState<string>();
  const [result, setResult] = useState<{
    validations?: {
      sequence: number | null;
      message: string;
      field?: string;
    }[];
  }>();
  const [failure, setFailure] = useState<string>();
  const send = async () => {
    try {
      const answer = await call<typeof result>("POST", `${API}upload`, {
        payload: content ?? "",
      });
      setResult(answer);
      if (!answer?.validations?.length) {
        onDone();
        onClose();
      }
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };
  return (
    <Dialog open={open} onClose={onClose} aria-labelledby={titleId}>
      <DialogTitle id={titleId}>{t("Import Users")}</DialogTitle>
      <DialogContent>
        <Stack spacing={2}>
          <label htmlFor={inputId}>{t("File")}</label>
          <input
            id={inputId}
            type="file"
            accept=".csv,text/csv"
            onChange={(event) => {
              const file = event.target.files?.[0];
              if (file) void file.text().then(setContent);
            }}
          />
          {(result?.validations ?? []).map((validation, index) => (
            <Alert key={index} severity="error">
              {validation.sequence !== null
                ? `${validation.sequence + 1}: `
                : ""}
              {validation.field ? `${validation.field}: ` : ""}
              {validation.message}
            </Alert>
          ))}
          {failure && <Alert severity="error">{failure}</Alert>}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t("Cancel")}</Button>
        <Button
          variant="contained"
          disabled={content === undefined}
          onClick={() => void send()}
        >
          {t("Import")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

export function AuthUser() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Auth", "dialogUser");
  const grid = useFormGrid("OPNsense", "Auth", "dialogUser", "dialogUser");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  const [tab, setTab] = useState(0);
  const [users, setUsers] = useState(0);
  const [keys, setKeys] = useState(0);
  const [importing, setImporting] = useState(false);
  const [asking, setAsking] = useState<string>();
  const [failure, setFailure] = useState<string>();
  const titleId = useId();

  const userOf = async (uuid: string) =>
    (await call<{ user?: Record<string, unknown> }>("GET", `${API}get/${uuid}`))
      .user;
  const certificates = async (uuid: string) => {
    const user = await userOf(uuid);
    if (user) navigate("/ui/trust/cert", `user=${shownValue(user, "name")}`);
  };
  const newKey = async (uuid: string) => {
    try {
      const user = await userOf(uuid);
      if (!user) return;
      const name = shownValue(user, "name");
      const made = await call<{
        key?: string;
        secret?: string;
        hostname?: string;
      }>("POST", `${API}add_api_key/${name}`, {});
      download(
        `key=${made.key ?? ""}\nsecret=${made.secret ?? ""}\n`,
        `${made.hostname ?? ""}_${name}_apikey.txt`,
      );
      setKeys((count) => count + 1);
    } catch (error: unknown) {
      setFailure(describe(error));
    }
  };
  const formatters = {
    username: (row: Row) => {
      const color =
        shownValue(row, "disabled") === "1"
          ? "text.disabled"
          : shownValue(row, "is_admin") === "1"
            ? "error.main"
            : "info.main";
      return (
        <Stack direction="row" spacing={0.5} sx={{ alignItems: "center" }}>
          <PersonIcon fontSize="small" sx={{ color }} />
          <span>{shownValue(row, "name")}</span>
          {shownValue(row, "shell_warning") === "1" && (
            <Tooltip
              title={t(
                "The login shell for this non-admin user is not active for security reasons.",
              )}
            >
              <WarningIcon fontSize="small" />
            </Tooltip>
          )}
        </Stack>
      );
    },
  };
  const rowCommands = (row: Row) => {
    const uuid = shownValue(row, "uuid");
    return (
      <>
        <Tooltip title={t("Search certificates by username")}>
          <IconButton
            size="small"
            aria-label={t("Search certificates by username")}
            onClick={() => void certificates(uuid)}
          >
            <VerifiedIcon fontSize="small" />
          </IconButton>
        </Tooltip>
        <Tooltip title={t("Create and download API key for this user")}>
          <IconButton
            size="small"
            aria-label={t("Create and download API key for this user")}
            onClick={() => setAsking(uuid)}
          >
            <ConfirmationNumberIcon fontSize="small" />
          </IconButton>
        </Tooltip>
      </>
    );
  };
  const actions = (
    <>
      <Tooltip title={t("Import csv")}>
        <IconButton
          aria-label={t("Import csv")}
          onClick={() => setImporting(true)}
        >
          <FileUploadIcon />
        </IconButton>
      </Tooltip>
      <Tooltip title={t("Export as csv")}>
        <IconButton
          aria-label={t("Export as csv")}
          onClick={() => window.open(`${API}download`)}
        >
          <TableChartIcon />
        </IconButton>
      </Tooltip>
    </>
  );

  return (
    <Stack spacing={2}>
      <Tabs value={tab} onChange={(_, next: number) => setTab(next)}>
        <Tab label={t("Users")} />
        <Tab label={t("ApiKeys")} />
      </Tabs>
      {failed instanceof Error && (
        <Alert severity="error">{failed.message}</Alert>
      )}
      {failure && <Alert severity="error">{failure}</Alert>}
      <Box hidden={tab !== 0}>
        {!dialog || !grid
          ? !failed && <LinearProgress />
          : !(dialog instanceof Error) &&
            !(grid instanceof Error) && (
              <ModelGrid
                grid={grid}
                dialog={dialog}
                title={t("Edit User")}
                formatters={formatters}
                commands={() => ["edit", "delete"]}
                rowCommands={rowCommands}
                renderers={{ "user.otp_seed": OtpSeed }}
                actions={actions}
                reload={users}
                endpoints={{
                  search: `${API}search/`,
                  get: `${API}get/`,
                  add: `${API}add/`,
                  set: `${API}set/`,
                  del: `${API}del/`,
                }}
              />
            )}
      </Box>
      {/* Built at load, as the stock page builds both grids. */}
      <Box hidden={tab !== 1}>
        <ModelGrid
          grid={apiKeyGrid(t)}
          commands={() => ["delete"]}
          reload={keys}
          endpoints={{
            search: `${API}search_api_key/`,
            get: "",
            del: `${API}del_api_key/`,
          }}
        />
      </Box>
      <ImportDialog
        open={importing}
        onClose={() => setImporting(false)}
        onDone={() => setUsers((count) => count + 1)}
      />
      <Dialog open={asking !== undefined} aria-labelledby={titleId}>
        <DialogTitle id={titleId}>{t("API key")}</DialogTitle>
        <DialogContent>{t("Generate and download API key?")}</DialogContent>
        <DialogActions>
          <Button onClick={() => setAsking(undefined)}>{t("Cancel")}</Button>
          <Button
            variant="contained"
            onClick={() => {
              const uuid = asking ?? "";
              setAsking(undefined);
              void newKey(uuid);
            }}
          >
            {t("Yes")}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
