// views/OPNsense/Trust/cert.volt: System: Trust: Certificates, the certificates grid over the
// `dialogCert` form. As the view's script does: the authority and user filters narrow the
// search, the "in use" column shows what holds a certificate, the method offered follows what
// the item holds and its rows show, the issuer fills the subject (`ca_info`), a key made for
// the browser is downloaded after the add, and each row has its certificate info and a
// download (PEM, or PKCS #12 with a password).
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
import TextField from "@mui/material/TextField";
import CheckIcon from "@mui/icons-material/Check";
import CloseIcon from "@mui/icons-material/Close";
import DownloadIcon from "@mui/icons-material/CloudDownload";
import InfoIcon from "@mui/icons-material/Info";
import LogoutIcon from "@mui/icons-material/Logout";
import PersonIcon from "@mui/icons-material/PersonOutlined";
import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useState,
  type ChangeEvent,
} from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { Field } from "../../forms/Field";
import type { FieldRenderer } from "../../forms/FormBody";
import type { FieldValue } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import type { SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { usePhone } from "../../phone";
import {
  byAction,
  pemOpened,
  download,
  InfoDialog,
  issuer,
  method,
} from "./shared";

const API = "/api/trust/cert/";

const text = (value: FieldValue | undefined) =>
  typeof value === "string" ? value : "";

/** The method the item loaded with (CertificatesField's rule, from what it holds), and the
 * methods the view leaves enabled for it. */
function offered(values: Record<string, FieldValue>): string[] {
  const [crt, csr, prv] = ["crt_payload", "csr_payload", "prv_payload"].map(
    (name) => text(values[`cert.${name}`]),
  );
  const loaded =
    csr && prv
      ? "import_csr"
      : csr
        ? "sign_csr"
        : crt && prv
          ? "reissue"
          : crt
            ? "manual"
            : "internal";
  if (loaded === "internal")
    return ["internal", "external", "import", "sign_csr"];
  if (loaded === "reissue") return ["reissue", "external"];
  if (loaded === "sign_csr") return ["sign_csr", "manual"];
  return [loaded];
}

interface Listed {
  rows?: { caref?: string; descr?: string; name?: string }[];
}

interface Generated {
  status: string;
  descr?: string;
  payload?: string;
  payload_b64?: string;
}

function Filter({
  label,
  options,
  value,
  onChange,
}: {
  label: string;
  options: [string, string][];
  value: string[];
  onChange: (value: string[]) => void;
}) {
  const id = useId();
  return (
    <FormControl size="small" sx={{ width: 200 }}>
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
        inputProps={{ id, multiple: true }}
      >
        {options.map(([option, name]) => (
          <option key={option} value={option}>
            {name}
          </option>
        ))}
      </NativeSelect>
    </FormControl>
  );
}

function DownloadDialog({
  uuid,
  onClose,
}: {
  uuid: string;
  onClose: () => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  const id = useId();
  const [type, setType] = useState("pkcs12");
  const [password, setPassword] = useState("");
  const fetchFile = () => {
    onClose();
    call<Generated>(
      "POST",
      `${API}generate_file/${uuid}/${type}`,
      password ? { password } : {},
    ).then(
      (data) => {
        const name = `${data.descr ?? ""}_`;
        if (data.payload_b64)
          download(data.payload_b64, `${name}cert.p12`, true);
        else if (data.payload) download(data.payload, `${name}${type}.pem`);
      },
      () => undefined,
    );
  };
  return (
    <Dialog
      fullScreen={phone}
      open
      onClose={onClose}
      aria-labelledby={`${id}-title`}
    >
      <DialogTitle id={`${id}-title`}>{t("Certificate download")}</DialogTitle>
      <DialogContent>
        <Stack spacing={2} sx={{ mt: 1 }}>
          <FormControl size="small" sx={{ minWidth: 240 }}>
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
              <option value="csr">Certificate Signing Request</option>
              <option value="crt">Certificate</option>
              <option value="prv">Private key</option>
              <option value="pkcs12">PKCS #12</option>
            </NativeSelect>
          </FormControl>
          {type === "pkcs12" && (
            <TextField
              size="small"
              type="password"
              label={t("Password")}
              value={password}
              onChange={(event) => setPassword(event.target.value)}
            />
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button onClick={fetchFile}>{t("Download")}</Button>
      </DialogActions>
    </Dialog>
  );
}

export function TrustCert() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Trust", "dialogCert");
  const grid = useFormGrid("OPNsense", "Trust", "dialogCert", "dialogCert");
  const [cas, setCas] = useState<[string, string][]>([]);
  const [users, setUsers] = useState<[string, string][]>([]);
  const [caFilter, setCaFilter] = useState<string[]>([]);
  const [userFilter, setUserFilter] = useState<string[]>([]);
  const [reload, setReload] = useState(0);
  const [info, setInfo] = useState<string>();
  const [downloading, setDownloading] = useState<string>();
  const [failure, setFailure] = useState<string>();
  const failed = [dialog, grid].find((found) => found instanceof Error);

  useEffect(() => {
    call<Listed>("GET", `${API}ca_list`).then(
      (data) =>
        setCas(
          (data.rows ?? []).map((row) => [row.caref ?? "", row.descr ?? ""]),
        ),
      () => undefined,
    );
    call<Listed>("GET", `${API}user_list`).then(
      (data) =>
        setUsers(
          (data.rows ?? []).map((row) => [row.name ?? "", row.name ?? ""]),
        ),
      () => undefined,
    );
  }, []);

  /** The common name, filled with the chosen user when left empty. */
  const commonname: FieldRenderer = useMemo(
    () =>
      ({ field, value, model, onChange }) => {
        return (
          <Field
            field={field}
            value={value}
            options={model.options[field.id]}
            placeholder={model.placeholders[field.id]}
            showHelp={false}
            onChange={(next) =>
              onChange(
                field.id,
                next === "" && userFilter.length > 0
                  ? userFilter.join(",")
                  : next,
              )
            }
          />
        );
      },
    [userFilter],
  );

  // The filters added to the grid's request, as cert.volt's requestHandler adds them to the
  // stock request (phrase, sort and page). One handler while the filters stay: a new one is
  // a new search.
  const withFilters = useCallback(
    (request: SearchRequest) => ({
      ...request,
      ...(caFilter.length > 0 ? { carefs: caFilter } : {}),
      ...(userFilter.length > 0 ? { user: userFilter } : {}),
    }),
    [caFilter, userFilter],
  );

  const showInfo = (uuid: string) => {
    call<{ stdout?: string }>("GET", `${API}raw_dump/${uuid}`).then(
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
              reload={reload}
              shown={byAction("cert.action")}
              opened={pemOpened("cert.action", [
                "import",
                "import_csr",
                "sign_csr",
              ])}
              renderers={{
                "cert.caref": issuer(API, "cert", true),
                "cert.action": method(offered),
                "cert.commonname": commonname,
              }}
              requestHandler={withFilters}
              actions={
                <Stack direction="row" spacing={1}>
                  <Filter
                    label={t("Authority")}
                    options={cas}
                    value={caFilter}
                    onChange={(value) => {
                      setCaFilter(value);
                      setReload((count) => count + 1);
                    }}
                  />
                  <Filter
                    label={t("User client certificate")}
                    options={users}
                    value={userFilter}
                    onChange={(value) => {
                      setUserFilter(value);
                      setReload((count) => count + 1);
                    }}
                  />
                </Stack>
              }
              formatters={{
                in_use: (row) => {
                  const uuid = typeof row.uuid === "string" ? row.uuid : "";
                  if (!uuid.includes("-"))
                    return <LogoutIcon fontSize="small" />;
                  if (row.in_use === "1") return <CheckIcon fontSize="small" />;
                  if (row.is_user === "1")
                    return <PersonIcon fontSize="small" />;
                  return <CloseIcon fontSize="small" />;
                },
              }}
              commands={(row) =>
                typeof row.uuid === "string" && row.uuid.includes("-")
                  ? ["edit", "copy", "delete"]
                  : []
              }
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
              onSaved={(answer) => {
                if (answer.private_key) download(answer.private_key, "key.pem");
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
        <InfoDialog text={info} onClose={() => setInfo(undefined)} />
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
