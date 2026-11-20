// views/OPNsense/Trust/crl.volt: System: Trust: Revocation, each CA with its revocation
// list (keyed by the CA's refid), edited over the `dialogCrl` form: the rows of the chosen
// method show, a certificate is revoked under one reason only, and each row has the list's
// info, its download and the OCSP demo index.
import Alert from "@mui/material/Alert";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import DownloadIcon from "@mui/icons-material/Download";
import CodeIcon from "@mui/icons-material/Code";
import InfoIcon from "@mui/icons-material/Info";
import { useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { Field } from "../../forms/Field";
import type { FieldRenderer } from "../../forms/FormBody";
import type { FormGrid } from "../../forms/types";
import { useForm } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { useTranslations } from "../../i18n";
import { byAction, download, InfoDialog } from "./shared";

const API = "/api/trust/crl/";

/** The view's own grid (`#grid-crl`): the CA, its list, the commands. */
function crlGrid(t: (text: string) => string): FormGrid {
  const column = (
    id: string,
    label: string,
    extra: Record<string, string> = {},
  ) => ({
    "column-id": id,
    label,
    type: "string",
    visible: "true",
    sortable: "true",
    identifier: "false",
    ...extra,
  });
  return {
    edit_dialog_id: "DialogCrl",
    table_id: "grid-crl",
    fields: [
      column("refid", t("ID"), { identifier: "true", visible: "false" }),
      column("descr", t("CA Name")),
      column("crl_descr", t("CRL Name")),
    ],
  };
}

const REASONS = 7;

/** `$(".revoked").change()`: a certificate chosen under one reason leaves the others. */
const revoked: FieldRenderer = ({ field, value, model, onChange }) => (
  <Field
    field={field}
    value={value}
    options={model.options[field.id]}
    placeholder={model.placeholders[field.id]}
    showHelp={false}
    onChange={(next) => {
      onChange(field.id, next);
      const chosenNow = Array.isArray(next) ? next : [];
      for (let code = 0; code < REASONS; code++) {
        const other = `crl.revoked_reason_${String(code)}`;
        if (other === field.id) continue;
        const current = model.values[other];
        if (!Array.isArray(current)) continue;
        const kept = current.filter((refid) => !chosenNow.includes(refid));
        if (kept.length !== current.length) onChange(other, kept);
      }
    }}
  />
);

interface Got {
  crl?: { text?: string; descr?: string };
}

export function TrustCrl() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Trust", "dialogCrl");
  const [info, setInfo] = useState<string>();
  const [failure, setFailure] = useState<string>();
  const renderers = Object.fromEntries(
    Array.from({ length: REASONS }, (_, code) => [
      `crl.revoked_reason_${String(code)}`,
      revoked,
    ]),
  );
  const get = <T,>(path: string, then: (data: T) => void): void => {
    call<T>("GET", path).then(then, (error: unknown) =>
      setFailure(describe(error)),
    );
  };
  return (
    <Stack spacing={2}>
      {dialog instanceof Error && (
        <Alert severity="error">{dialog.message}</Alert>
      )}
      {failure && <Alert severity="error">{failure}</Alert>}
      <Tabs value="cert">
        <Tab value="cert" label={t("Index")} />
      </Tabs>
      {!dialog ? (
        <LinearProgress />
      ) : (
        !(dialog instanceof Error) && (
          <ModelGrid
            grid={crlGrid(t)}
            dialog={dialog}
            title={t("Revocation")}
            datakey="refid"
            shown={byAction("crl.crlmethod", "crlmethod")}
            renderers={renderers}
            commands={() => ["edit", "delete"]}
            rowCommands={(row) => {
              const refid = typeof row.refid === "string" ? row.refid : "";
              return (
                <>
                  <IconButton
                    size="small"
                    title={t("show certificate info")}
                    aria-label={t("show certificate info")}
                    onClick={() =>
                      get<{ stdout?: string }>(
                        `${API}raw_dump/${refid}`,
                        (data) => {
                          if (data.stdout) setInfo(data.stdout);
                        },
                      )
                    }
                  >
                    <InfoIcon fontSize="small" />
                  </IconButton>
                  <IconButton
                    size="small"
                    title={t("Download CRL when available")}
                    aria-label={t("Download CRL when available")}
                    onClick={() =>
                      get<Got>(`${API}get/${refid}`, (data) => {
                        if (data.crl?.text)
                          download(
                            data.crl.text,
                            `${data.crl.descr ?? ""}.crl`,
                          );
                      })
                    }
                  >
                    <DownloadIcon fontSize="small" />
                  </IconButton>
                  <IconButton
                    size="small"
                    title={t("Download OCSP demo index")}
                    aria-label={t("Download OCSP demo index")}
                    onClick={() =>
                      get<{ payload?: string }>(
                        `${API}get_ocsp_info_data/${refid}`,
                        (data) => {
                          if (data.payload) download(data.payload, "index.txt");
                        },
                      )
                    }
                  >
                    <CodeIcon fontSize="small" />
                  </IconButton>
                </>
              );
            }}
            endpoints={{
              search: `${API}search/`,
              get: `${API}get/`,
              set: `${API}set/`,
              del: `${API}del/`,
            }}
          />
        )
      )}
      {info !== undefined && (
        <InfoDialog text={info} onClose={() => setInfo(undefined)} />
      )}
    </Stack>
  );
}
