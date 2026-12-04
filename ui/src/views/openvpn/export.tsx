// views/OPNsense/OpenVPN/export.volt: VPN: OpenVPN: Client Export, the export_options form
// over the chosen server's presets (`export/providers`), the export types
// (`export/templates`), whose supported options alone show, and the server's accounts
// (`export/accounts/<vpnid>`), each downloading its file (`export/download/<vpnid>/<certref>`)
// with the form's values, as saveFormToEndpoint() posts them.
import DownloadIcon from "@mui/icons-material/CloudDownload";
import Alert from "@mui/material/Alert";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import { useEffect, useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { Field } from "../../forms/Field";
import {
  FormBody,
  type FieldRenderer,
  type Messages,
  type Shown,
  type View,
} from "../../forms/FormBody";
import { toModel, type ModelData } from "../../forms/model";
import type { FieldValue, FormDefinition } from "../../forms/types";
import { useForm } from "../../forms/useForm";
import { useTranslations } from "../../i18n";
import { chosen, download } from "../trust/shared";

const API = "/api/openvpn/export/";
const FIELD = "openvpn_export.";

type Presets = Record<string, unknown>;

/** A preset's value as the form shows it: text or a number as text, anything else "". */
const textOf = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";
interface Template {
  name: string;
  supportedOptions: string[];
}
interface Account {
  description: string;
  users: string[];
}
interface Downloaded {
  result?: string;
  filename?: string;
  filetype?: string;
  content?: string;
  validations?: Messages;
}

/** The server change handler: each preset into its field, a checkbox on "1", a select only
 * when the preset has a value. */
function filled(
  form: FormDefinition,
  values: Record<string, FieldValue>,
  presets: Presets,
): Record<string, FieldValue> {
  const next = { ...values };
  for (const section of form.sections)
    for (const field of section.children) {
      const key = field.id.slice(FIELD.length);
      if (!(key in presets)) continue;
      const preset = presets[key];
      const text = textOf(preset);
      if (field.type === "checkbox") next[field.id] = preset === "1";
      else if (field.type === "dropdown") {
        if (text) next[field.id] = [text];
      } else next[field.id] = text;
    }
  return next;
}

/** The p12 password with the stock page's confirmation beside it, warned on a mismatch. */
const password: FieldRenderer = ({ field, value, error, onChange, model }) => {
  const confirm = model.values[`${FIELD}p12_password_confirm`];
  const mismatch =
    (typeof value === "string" ? value : "") !==
    (typeof confirm === "string" ? confirm : "");
  return (
    <Stack spacing={1}>
      <Field
        field={field}
        value={value}
        error={error}
        showHelp={false}
        onChange={(next) => onChange(field.id, next)}
      />
      <TextField
        type="password"
        size="small"
        error={mismatch}
        value={typeof confirm === "string" ? confirm : ""}
        slotProps={{
          htmlInput: { "aria-label": `${field.label ?? ""} confirm` },
        }}
        onChange={(event) =>
          onChange(`${FIELD}p12_password_confirm`, event.target.value)
        }
      />
    </Stack>
  );
};

export function OpenVpnExport() {
  const t = useTranslations();
  const form = useForm("OPNsense", "OpenVPN", "export_options");
  const [servers, setServers] = useState<Record<string, Presets>>();
  const [templates, setTemplates] = useState<Record<string, Template>>({});
  const [model, setModel] = useState<ModelData>({
    values: {},
    options: {},
    placeholders: {},
  });
  const [accounts, setAccounts] = useState<[string, Account][]>([]);
  const [errors, setErrors] = useState<Messages>({});
  const [view, setView] = useState<View>({
    advanced: false,
    help: false,
    tab: 0,
  });
  const [needle, setNeedle] = useState("");
  const [failure, setFailure] = useState<string>();
  const vpnid = chosen(model.values[`${FIELD}servers`]);

  useEffect(() => {
    if (!form || form instanceof Error) return;
    let gone = false;
    void (async () => {
      try {
        const found = await call<Record<string, Presets>>(
          "GET",
          `${API}providers/`,
        );
        const types = await call<Record<string, Template>>(
          "GET",
          `${API}templates/`,
        );
        if (gone) return;
        const first = Object.values(found)[0];
        setServers(found);
        setTemplates(types);
        // A select starts on its first option, the presets of the server then applied; with
        // no server nothing is selected.
        const start: Record<string, FieldValue> = {
          [`${FIELD}servers`]: first ? [textOf(first.vpnid)] : [],
          [`${FIELD}template`]: [Object.keys(types)[0] ?? ""],
        };
        setModel({
          values: filled(form, start, first ?? {}),
          options: {
            [`${FIELD}servers`]: Object.values(found).map((record) => ({
              value: textOf(record.vpnid),
              label: textOf(record.name),
              optgroup: "",
            })),
            [`${FIELD}template`]: Object.entries(types).map(
              ([key, record]) => ({
                value: key,
                label: record.name,
                optgroup: "",
              }),
            ),
          },
          placeholders: {},
        });
      } catch (thrown: unknown) {
        if (!gone) setFailure(describe(thrown));
      }
    })();
    return () => {
      gone = true;
    };
  }, [form]);

  useEffect(() => {
    if (!vpnid) return;
    let gone = false;
    call<Record<string, Account>>("GET", `${API}accounts/${vpnid}`)
      .then((found) => !gone && setAccounts(Object.entries(found)))
      .catch((thrown: unknown) => !gone && setFailure(describe(thrown)));
    return () => {
      gone = true;
    };
  }, [vpnid]);

  if (form instanceof Error)
    return <Alert severity="error">{form.message}</Alert>;
  if (!form || !servers)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );

  const supported =
    templates[chosen(model.values[`${FIELD}template`])]?.supportedOptions ?? [];
  const shown: Shown = (field, values) => {
    const classes =
      typeof field.style === "string" ? field.style.split(" ") : [];
    const key = "id" in field ? field.id.slice(FIELD.length) : "";
    if (classes.includes("export_option") && !supported.includes(key))
      return false;
    // "hide pkcs12 password when not applicable"
    if (
      key === "p12_password" &&
      values[`${FIELD}cryptoapi`] === true &&
      supported.includes("cryptoapi")
    )
      return false;
    return true;
  };
  const change = (id: string, value: FieldValue) => {
    setModel((current) => {
      let values = { ...current.values, [id]: value };
      const picked = servers[chosen(value)];
      if (id === `${FIELD}servers` && picked)
        values = filled(form, values, picked);
      return { ...current, values };
    });
  };
  const exportFor = async (certref: string) => {
    setFailure(undefined);
    try {
      const body = toModel(form, model.values) as {
        openvpn_export?: Record<string, unknown>;
      };
      const confirm = model.values[`${FIELD}p12_password_confirm`];
      body.openvpn_export = {
        ...body.openvpn_export,
        p12_password_confirm: typeof confirm === "string" ? confirm : "",
      };
      const answer = await call<Downloaded>(
        "POST",
        `${API}download/${vpnid}/${certref}/`,
        body,
      );
      setErrors(answer.validations ?? {});
      if (answer.filename !== undefined && answer.content !== undefined)
        download(answer.content, answer.filename, true);
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    }
  };
  const lower = needle.toLowerCase();
  const rows = accounts.filter(
    ([, account]) =>
      !lower ||
      `${account.description}${account.users.join(",")}`
        .toLowerCase()
        .includes(lower),
  );
  return (
    <Stack spacing={2}>
      {failure && <Alert severity="error">{failure}</Alert>}
      <Paper sx={{ p: 2 }}>
        <FormBody
          form={form}
          model={model}
          errors={errors}
          view={view}
          onView={setView}
          onChange={change}
          shown={shown}
          renderers={{ [`${FIELD}p12_password`]: password }}
        />
      </Paper>
      <Paper>
        <Stack
          direction="row"
          sx={{ p: 2, justifyContent: "space-between", alignItems: "center" }}
        >
          <Typography variant="subtitle1">
            {t("Accounts / certificates")}
          </Typography>
          <TextField
            size="small"
            placeholder={t("Search")}
            value={needle}
            onChange={(event) => setNeedle(event.target.value)}
          />
        </Stack>
        <Table size="small">
          <TableHead>
            <TableRow>
              <TableCell>{t("Certificate")}</TableCell>
              <TableCell>{t("Linked user")}</TableCell>
              <TableCell />
            </TableRow>
          </TableHead>
          <TableBody>
            {rows.map(([certref, account]) => (
              <TableRow key={certref}>
                <TableCell>{account.description}</TableCell>
                <TableCell>{account.users.join(",")}</TableCell>
                <TableCell>
                  <IconButton
                    size="small"
                    aria-label={t("Download")}
                    onClick={() => void exportFor(certref)}
                  >
                    <DownloadIcon fontSize="small" />
                  </IconButton>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Paper>
    </Stack>
  );
}
