// views/OPNsense/Trust/ca.volt: System: Trust: Authorities, the authorities grid over the
// `dialogCa` form. As the view's script does: the rows of the chosen method show (the Key
// and General sections and the issuer for a CA made here, the OCSP URI for an internal
// one), a stored CA offers only "existing" as its method, choosing an issuer fills the
// subject from it (`ca_info`), and each row has its certificate info (`raw_dump`) and a
// download (`generate_file`).
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControl from "@mui/material/FormControl";
import IconButton from "@mui/material/IconButton";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import Box from "@mui/material/Box";
import DownloadIcon from "@mui/icons-material/CloudDownload";
import InfoIcon from "@mui/icons-material/Info";
import { useId, useState, type ChangeEvent } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { Field } from "../../forms/Field";
import type { FieldRenderer, Shown } from "../../forms/FormBody";
import type { FieldValue } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";

const API = "/api/trust/ca/";

/** The chosen method, from a dropdown's value. */
function chosen(value: FieldValue | undefined): string {
  const first = Array.isArray(value) ? value[0] : value;
  return typeof first === "string" ? first : "";
}

/** `$(".action")`: a row or section with the `action` class shows for its methods only. */
const byAction: Shown = (field, values) => {
  const classes = typeof field.style === "string" ? field.style.split(" ") : [];
  if (!classes.includes("action")) return true;
  return classes.includes(`action_${chosen(values["ca.action"])}`);
};

/** `download_content()`: `text` saved by the browser as `name`. */
function download(text: string, name: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(
    new Blob([text], { type: "application/octet-stream" }),
  );
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}

/** `ca_info`'s fields the view copies into the form, when the answer has them. */
const COPIED = [
  "city",
  "state",
  "country",
  "name",
  "email",
  "organization",
  "ocsp_uri",
];

/** The issuer, with the view's change handler: the chosen CA's subject fills the form. */
const issuer: FieldRenderer = ({ field, value, model, onChange }) => (
  <Field
    field={field}
    value={value}
    options={model.options[field.id]}
    placeholder={model.placeholders[field.id]}
    showHelp={false}
    onChange={(next) => {
      onChange(field.id, next);
      const caref = chosen(next);
      call<Record<string, unknown>>("GET", `${API}ca_info/${caref}`).then(
        (info) => {
          if (info.name === undefined) return;
          for (const name of COPIED) {
            const found = info[name];
            if (typeof found === "string" && found !== "")
              onChange(`ca.${name}`, found);
          }
        },
        () => undefined,
      );
    }}
  />
);

/** The method: a stored CA (it has its validity) offers only "existing". */
const method: FieldRenderer = ({ field, value, model, onChange }) => {
  const stored =
    typeof model.values["ca.valid_from"] === "string" &&
    model.values["ca.valid_from"] !== "";
  const options = model.options[field.id];
  const offered = stored
    ? options?.filter((option) => option.value === "existing")
    : options;
  return (
    <Field
      field={field}
      value={value}
      options={offered}
      placeholder={model.placeholders[field.id]}
      showHelp={false}
      onChange={(next) => onChange(field.id, next)}
    />
  );
};

interface Dump {
  stdout?: string;
}

interface Generated {
  status: string;
  descr?: string;
  payload?: string;
}

function DownloadDialog({
  uuid,
  onClose,
}: {
  uuid: string;
  onClose: () => void;
}) {
  const t = useTranslations();
  const id = useId();
  const [type, setType] = useState("crt");
  const fetchFile = () => {
    onClose();
    call<Generated>("POST", `${API}generate_file/${uuid}/${type}`, {}).then(
      (data) => {
        if (data.payload !== undefined)
          download(data.payload, `${data.descr ?? ""}_${type}.pem`);
      },
      () => undefined,
    );
  };
  return (
    <Dialog open onClose={onClose} aria-labelledby={`${id}-title`}>
      <DialogTitle id={`${id}-title`}>{t("Certificate download")}</DialogTitle>
      <DialogContent>
        <FormControl size="small" sx={{ minWidth: 240, mt: 1 }}>
          <InputLabel shrink htmlFor={id}>
            {t("File type")}
          </InputLabel>
          <NativeSelect
            value={type}
            onChange={(event: ChangeEvent<HTMLSelectElement>) =>
              setType(event.target.value)
            }
            input={<OutlinedInput label={t("File type")} notched />}
            inputProps={{ id }}
          >
            <option value="crt">Certificate</option>
            <option value="prv">Private key</option>
          </NativeSelect>
        </FormControl>
      </DialogContent>
      <DialogActions>
        <Button onClick={fetchFile}>{t("Download")}</Button>
      </DialogActions>
    </Dialog>
  );
}

export function TrustCa() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Trust", "dialogCa");
  const grid = useFormGrid("OPNsense", "Trust", "dialogCa", "dialogCa");
  const [info, setInfo] = useState<string>();
  const [downloading, setDownloading] = useState<string>();
  const [failure, setFailure] = useState<string>();
  const failed = [dialog, grid].find((found) => found instanceof Error);
  const titleId = useId();

  const showInfo = (uuid: string) => {
    call<Dump>("GET", `${API}raw_dump/${uuid}`).then(
      (data) => {
        if (data.stdout) setInfo(data.stdout);
      },
      (error: unknown) => setFailure(describe(error)),
    );
  };

  return (
    <Stack spacing={2}>
      {failed instanceof Error && (
        <Alert severity="error">{failed.message}</Alert>
      )}
      {failure && <Alert severity="error">{failure}</Alert>}
      <Tabs value="cert">
        <Tab value="cert" label={t("Certificates")} />
      </Tabs>
      {!dialog || !grid
        ? !failed && <LinearProgress />
        : !(dialog instanceof Error) &&
          !(grid instanceof Error) && (
            <ModelGrid
              grid={grid}
              dialog={dialog}
              title={t("Edit Certificate")}
              shown={byAction}
              renderers={{ "ca.caref": issuer, "ca.action": method }}
              rowCommands={(row) => {
                const uuid = typeof row.uuid === "string" ? row.uuid : "";
                return (
                  <>
                    <IconButton
                      size="small"
                      title={t("show certificate info")}
                      aria-label={t("show certificate info")}
                      onClick={() => showInfo(uuid)}
                    >
                      <InfoIcon fontSize="small" />
                    </IconButton>
                    <IconButton
                      size="small"
                      title={t("Download")}
                      aria-label={t("Download")}
                      onClick={() => setDownloading(uuid)}
                    >
                      <DownloadIcon fontSize="small" />
                    </IconButton>
                  </>
                );
              }}
              endpoints={{
                search: `${API}search/`,
                get: `${API}get/`,
                add: `${API}add/`,
                set: `${API}set/`,
                del: `${API}del/`,
              }}
            />
          )}
      {info !== undefined && (
        <Dialog
          open
          onClose={() => setInfo(undefined)}
          maxWidth="lg"
          aria-labelledby={titleId}
        >
          <DialogTitle id={titleId}>{t("Certificate info")}</DialogTitle>
          <DialogContent>
            <Box
              component="pre"
              sx={{ fontFamily: "monospace", whiteSpace: "pre", m: 0 }}
            >
              {info}
            </Box>
          </DialogContent>
          <DialogActions>
            <Button onClick={() => setInfo(undefined)}>{t("Close")}</Button>
          </DialogActions>
        </Dialog>
      )}
      {downloading !== undefined && (
        <DownloadDialog
          uuid={downloading}
          onClose={() => setDownloading(undefined)}
        />
      )}
    </Stack>
  );
}
