// views/OPNsense/CaptivePortal/index.volt: Services: Captive Portal: Administration. The
// zones grid with dialogZone (the allowed origins row shown, as updateCorsOriginsVisibility()
// does, only in advanced mode with "Specific origins"), the templates grid (Download opens
// get_template/<fileid>/, Edit and "Add template" open the upload dialog, the file posted
// as base64 `content`; "Download default template" opens get_template/), and Apply's
// reconfigure under both tabs.
import AddIcon from "@mui/icons-material/Add";
import DownloadIcon from "@mui/icons-material/Download";
import EditIcon from "@mui/icons-material/Edit";
import UploadIcon from "@mui/icons-material/Upload";
import Alert from "@mui/material/Alert";
import AlertTitle from "@mui/material/AlertTitle";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import CircularProgress from "@mui/material/CircularProgress";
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
import { type ChangeEvent, useEffect, useState } from "react";
import { call } from "../../api";
import { describe, refused } from "../../forms/describe";
import type { Shown } from "../../forms/FormBody";
import type { FieldValue, FormDefinition, FormGrid } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { usePhone } from "../../phone";
import { ServiceControl } from "../../service/ServiceControl";

const S = "/api/captiveportal/settings/";
const T = "/api/captiveportal/template/";
const RECONFIGURE = "/api/captiveportal/service/reconfigure";
const TABS = ["#zones", "#template"] as const;

const text = (value: unknown) =>
  typeof value === "string"
    ? value
    : typeof value === "number" || typeof value === "boolean"
      ? String(value)
      : "";

/** The allowed origins row, only with "Specific origins" (advanced mode is FormBody's). */
const shown: Shown = (item, values: Record<string, FieldValue>) =>
  "children" in item ||
  item.id !== "zone.corsOrigins" ||
  [values["zone.corsPolicy"]].flat().includes("listed");

function templatesGrid(t: (text: string) => string): FormGrid {
  const column = (
    id: string,
    label: string,
    visible: boolean,
    key = false,
  ) => ({
    "column-id": id,
    label: t(label),
    type: "string",
    visible: String(visible),
    sortable: "true",
    identifier: String(key),
  });
  return {
    edit_dialog_id: "",
    table_id: "grid-templates",
    fields: [
      column("fileid", "Fileid", false),
      column("name", "Name", true),
      column("uuid", "ID", false, true),
    ],
  };
}

/** The template being uploaded: a new one (no uuid) or a row's. */
interface Upload {
  uuid: string;
  name: string;
}

/** The file as `btoa()` of its bytes, as the volt's readAsBinaryString() gives. */
async function base64(file: File): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

function TemplateDialog({
  upload,
  onClose,
  onSaved,
}: {
  upload: Upload;
  onClose: () => void;
  onSaved: () => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  const [name, setName] = useState(upload.name);
  const [content, setContent] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const pick = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    if (file) setContent(await base64(file));
  };
  const save = async () => {
    setBusy(true);
    setError(undefined);
    try {
      const request: Record<string, string> = { name, content };
      if (upload.uuid !== "") request.uuid = upload.uuid;
      const answer = await call<Record<string, unknown>>(
        "POST",
        `${T}save_template`,
        request,
      );
      // `data['error'] == undefined`: null counts as none.
      if (answer.error == null) onSaved();
      else setError(text(answer.error));
    } catch (failure: unknown) {
      setError(describe(failure));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog fullScreen={phone} open onClose={onClose} maxWidth="md" fullWidth>
      <DialogTitle>{t("Upload file")}</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ pt: 1 }}>
          <TextField
            id="templateName"
            label={t("Template name")}
            placeholder="Name"
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
          <Box>
            <label htmlFor="input_filename">{t("File input")}</label>{" "}
            <input
              id="input_filename"
              type="file"
              onChange={(event) => void pick(event)}
            />
          </Box>
          {error !== undefined && (
            <Alert severity="warning">
              <AlertTitle>{t("Error uploading template")}</AlertTitle>
              {error}
            </Alert>
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button
          disabled={busy}
          onClick={() => void save()}
          endIcon={busy ? <CircularProgress size={16} /> : <UploadIcon />}
        >
          {t("Upload")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

export function CaptivePortal() {
  const dialog = useForm("OPNsense", "CaptivePortal", "dialogZone");
  const grid = useFormGrid(
    "OPNsense",
    "CaptivePortal",
    "dialogZone",
    "dialogZone",
  );
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid) return <LinearProgress />;
  return (
    <Administration dialog={dialog as FormDefinition} grid={grid as FormGrid} />
  );
}

function Administration({
  dialog,
  grid,
}: {
  dialog: FormDefinition;
  grid: FormGrid;
}) {
  const t = useTranslations();
  const fromHash = () =>
    TABS.find((tab) => tab === window.location.hash) ?? "#zones";
  const [tab, setTab] = useState<string>(fromHash);
  // The templates grid loads the first time its tab is shown.
  const [templatesShown, setTemplatesShown] = useState(tab === "#template");
  const [reload, setReload] = useState(0);
  const [upload, setUpload] = useState<Upload>();
  const [applied, setApplied] = useState(0);
  const [applying, setApplying] = useState(false);
  const [warning, setWarning] = useState<string>();
  const [templates] = useState(() => templatesGrid(t));
  const show = (next: string) => {
    setTab(next);
    if (next === "#template") setTemplatesShown(true);
  };
  useEffect(() => {
    const follow = () => show(fromHash());
    window.addEventListener("hashchange", follow);
    return () => window.removeEventListener("hashchange", follow);
  });
  const apply = async () => {
    setWarning(undefined);
    setApplying(true);
    try {
      setWarning(refused(await call<unknown>("POST", RECONFIGURE, {})));
      setApplied((count) => count + 1);
    } catch (error: unknown) {
      setWarning(describe(error));
    } finally {
      setApplying(false);
    }
  };
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="captiveportal" refresh={applied} />
      </Stack>
      <Tabs
        value={tab}
        onChange={(_, value: string) => {
          show(value);
          window.history.pushState(null, "", value);
        }}
      >
        <Tab value="#zones" label={t("Zones")} />
        <Tab value="#template" label={t("Templates")} />
      </Tabs>
      <Box hidden={tab !== "#zones"}>
        <ModelGrid
          grid={grid}
          dialog={dialog}
          title={t("Edit zone")}
          shown={shown}
          endpoints={{
            search: `${S}search_zones`,
            get: `${S}get_zone/`,
            set: `${S}set_zone/`,
            add: `${S}add_zone/`,
            del: `${S}del_zone/`,
            toggle: `${S}toggle_zone/`,
          }}
        />
      </Box>
      <Box hidden={tab !== "#template"}>
        {templatesShown && (
          <ModelGrid
            grid={templates}
            reload={reload}
            select={false}
            endpoints={{
              search: `${T}search_templates`,
              get: "",
              del: `${T}del_template/`,
            }}
            commands={() => ["delete"]}
            rowCommands={(row: Row) => (
              <>
                <IconButton
                  size="small"
                  aria-label={t("Download")}
                  title={t("Download")}
                  onClick={() =>
                    window.open(
                      `${T}get_template/${text(row.fileid)}/`,
                      "downloadTemplate",
                    )
                  }
                >
                  <DownloadIcon fontSize="small" />
                </IconButton>
                <IconButton
                  size="small"
                  aria-label={t("Edit")}
                  title={t("Edit")}
                  onClick={() =>
                    setUpload({ uuid: text(row.uuid), name: text(row.name) })
                  }
                >
                  <EditIcon fontSize="small" />
                </IconButton>
              </>
            )}
            actions={
              <Stack direction="row" spacing={1}>
                <IconButton
                  size="small"
                  color="primary"
                  aria-label={t("Add template")}
                  title={t("Add template")}
                  onClick={() => setUpload({ uuid: "", name: "" })}
                >
                  <AddIcon fontSize="small" />
                </IconButton>
                <IconButton
                  size="small"
                  aria-label={t("Download default template")}
                  title={t("Download default template")}
                  onClick={() =>
                    window.open(`${T}get_template/`, "downloadTemplate")
                  }
                >
                  <DownloadIcon fontSize="small" />
                </IconButton>
              </Stack>
            }
          />
        )}
      </Box>
      {upload && (
        <TemplateDialog
          upload={upload}
          onClose={() => setUpload(undefined)}
          onSaved={() => {
            setUpload(undefined);
            setReload((count) => count + 1);
          }}
        />
      )}
      {warning && <Alert severity="warning">{warning}</Alert>}
      <Box>
        <Button
          variant="contained"
          disabled={applying}
          onClick={() => void apply()}
          endIcon={applying ? <CircularProgress size={16} /> : null}
        >
          {t("Apply")}
        </Button>
      </Box>
    </Stack>
  );
}
