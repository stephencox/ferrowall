// views/OPNsense/IPsec/tunnels.volt: VPN: IPsec: Tunnels, the legacy phase 1 and phase 2
// entries. The end-of-life notice (its version from the core's, as the volt renders it);
// while the legacy subsystem is dirty (`legacy_subsystem/status`), its Apply changes
// (`apply_config`) and the answer's message; the phase 1 grid, one row selected (the first
// at first), and the selected one's phase 2 entries; edit, copy and add as links to the
// legacy pages, toggle and delete through `tunnel/…`; Enable IPsec (`tunnel/toggle`).
import AddIcon from "@mui/icons-material/Add";
import ContentCopyIcon from "@mui/icons-material/ContentCopy";
import EditIcon from "@mui/icons-material/Edit";
import RadioButtonCheckedIcon from "@mui/icons-material/RadioButtonChecked";
import RadioButtonUncheckedIcon from "@mui/icons-material/RadioButtonUnchecked";
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import CircularProgress from "@mui/material/CircularProgress";
import FormControlLabel from "@mui/material/FormControlLabel";
import IconButton from "@mui/material/IconButton";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import type { FormGrid } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";
import type { ShellFacts } from "../../shell/types";

const API = "/api/ipsec/";

type Column = [id: string, label: string, extra?: Record<string, string>];

function gridOf(id: string, columns: Column[]): FormGrid {
  return {
    edit_dialog_id: "",
    table_id: id,
    fields: columns.map(([column, label, extra]) => ({
      "column-id": column,
      label,
      type: "string",
      visible: "true",
      sortable: "true",
      identifier: "false",
      ...extra,
    })),
  };
}

interface Status {
  enabled?: boolean;
  isDirty?: boolean;
}

/** The volt's notice: maintenance ends at 26.1 for a .1 or .7 release, else at 26.4. */
function endOfLine(version: string) {
  const minor = version.split(".")[1] ?? "1";
  return ["1", "7"].includes(minor) ? "26.1" : "26.4";
}

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

/** A command the stock page sends to a legacy page. */
function legacyLink(label: string, href: string, icon: ReactNode) {
  return (
    <IconButton key={label} size="small" aria-label={label} href={href}>
      {icon}
    </IconButton>
  );
}

export function IpsecTunnels() {
  const t = useTranslations();
  const [version, setVersion] = useState<string>();
  const [status, setStatus] = useState<Status>({});
  const [message, setMessage] = useState<string>();
  const [applying, setApplying] = useState(false);
  const [applied, setApplied] = useState(0);
  const [selected, setSelected] = useState<number>();
  const [phase2, setPhase2] = useState(0);
  const [failure, setFailure] = useState<string>();
  const refresh = useCallback(() => {
    call<Status>("POST", `${API}legacy_subsystem/status`, {}).then(
      setStatus,
      (thrown: unknown) => setFailure(describe(thrown)),
    );
  }, []);
  useEffect(() => {
    call<ShellFacts>("GET", "/ferrowall/shell").then(
      (facts) => setVersion(facts.product_version),
      () => setVersion(""),
    );
    refresh();
  }, [refresh]);
  const select = (id: number) => {
    setSelected(id);
    setPhase2((count) => count + 1);
  };
  const apply = async () => {
    setApplying(true);
    try {
      const answer = await call<{ message?: string }>(
        "POST",
        `${API}legacy_subsystem/apply_config`,
        {},
      );
      if (answer.message) setMessage(answer.message);
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    } finally {
      setApplying(false);
      refresh();
      setApplied((count) => count + 1);
    }
  };
  const toggleIpsec = async () => {
    try {
      await call<unknown>("POST", `${API}tunnel/toggle`, {});
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    }
    refresh();
  };
  const phase1Commands = (row: Row) => {
    const id = Number(row.id);
    return [
      <IconButton
        key="select"
        size="small"
        aria-label={t("Select")}
        aria-pressed={selected === id}
        onClick={() => select(id)}
      >
        {selected === id ? (
          <RadioButtonCheckedIcon fontSize="small" />
        ) : (
          <RadioButtonUncheckedIcon fontSize="small" />
        )}
      </IconButton>,
      legacyLink(
        t("add phase 2 entry"),
        `/vpn_ipsec_phase2.php?ikeid=${text(row.id)}`,
        <AddIcon fontSize="small" />,
      ),
      legacyLink(
        t("Edit"),
        `/vpn_ipsec_phase1.php?p1index=${text(row.seqid)}`,
        <EditIcon fontSize="small" />,
      ),
      legacyLink(
        t("Clone"),
        `/vpn_ipsec_phase1.php?dup=${text(row.seqid)}`,
        <ContentCopyIcon fontSize="small" />,
      ),
    ];
  };
  const phase2Commands = (row: Row) => [
    legacyLink(
      t("Edit"),
      `/vpn_ipsec_phase2.php?p2index=${text(row.uniqid)}`,
      <EditIcon fontSize="small" />,
    ),
    legacyLink(
      t("Clone"),
      `/vpn_ipsec_phase2.php?dup=${text(row.uniqid)}`,
      <ContentCopyIcon fontSize="small" />,
    ),
  ];
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="ipsec" refresh={applied} />
      </Stack>
      {version !== undefined && (
        <Alert severity="warning">
          <strong>
            {t(
              "This component is reaching the end of the line, official maintenance will end as of version %s",
            ).replace("%s", endOfLine(version))}
          </strong>
        </Alert>
      )}
      {failure && <Alert severity="error">{failure}</Alert>}
      {message && !status.isDirty && <Alert severity="info">{message}</Alert>}
      {status.isDirty && (
        <Alert
          severity="info"
          action={
            <Button
              variant="contained"
              disabled={applying}
              onClick={() => void apply()}
              startIcon={applying ? <CircularProgress size={16} /> : undefined}
            >
              {t("Apply changes")}
            </Button>
          }
        >
          {t("The IPsec tunnel configuration has been changed.")}
          <br />
          {t("You must apply the changes in order for them to take effect.")}
        </Alert>
      )}
      <Paper sx={{ p: 2 }}>
        <Typography
          variant="subtitle1"
          sx={{ fontStyle: "italic", fontWeight: 800 }}
        >
          {t("Phase 1")}
        </Typography>
        <ModelGrid
          grid={gridOf("grid-phase1", [
            [
              "enabled",
              t("Enabled"),
              { formatter: "rowtoggle", sortable: "false" },
            ],
            [
              "id",
              t("ikeid"),
              { type: "numeric", identifier: "true", visible: "false" },
            ],
            ["seqid", t("seqid"), { type: "numeric", visible: "false" }],
            ["type", t("Type")],
            ["remote_gateway", t("Remote Gateway"), { formatter: "gateway" }],
            ["mode", t("Mode")],
            ["proposal", t("Phase 1 Proposal")],
            ["authentication", t("Authentication")],
            ["description", t("Description")],
          ])}
          datakey="id"
          select={false}
          rowCounts={[7, 20, 50, 100, 200, 500]}
          commands={() => ["delete"]}
          rowCommands={phase1Commands}
          formatters={{
            gateway: (row) =>
              row.mobile === true ? (
                <strong>{t("Mobile Client")}</strong>
              ) : (
                text(row.remote_gateway)
              ),
          }}
          onResult={(answer) => {
            refresh();
            const rows = answer.rows ?? [];
            const known = rows.some((row) => Number(row.id) === selected);
            if (!known && rows[0]) select(Number(rows[0].id));
          }}
          onSaved={refresh}
          endpoints={{
            search: `${API}tunnel/search_phase1`,
            get: "",
            del: `${API}tunnel/del_phase1/`,
            toggle: `${API}tunnel/toggle_phase1/`,
          }}
        />
      </Paper>
      <Paper sx={{ p: 2 }}>
        <Typography
          variant="subtitle1"
          sx={{ fontStyle: "italic", fontWeight: 800 }}
        >
          {t("Phase 2")}
        </Typography>
        <ModelGrid
          grid={gridOf("grid-phase2", [
            [
              "enabled",
              t("Enabled"),
              { formatter: "rowtoggle", sortable: "false" },
            ],
            [
              "id",
              "ID",
              { type: "numeric", identifier: "true", visible: "false" },
            ],
            ["uniqid", t("uniqid"), { visible: "false" }],
            ["reqid", t("Reqid")],
            ["type", t("Type"), { formatter: "mode_type", sortable: "false" }],
            ["local_subnet", t("Local Subnet")],
            ["remote_subnet", t("Remote Subnet")],
            ["proposal", t("Phase 2 Proposal")],
            ["description", t("Description")],
          ])}
          select={false}
          reload={phase2}
          rowCounts={[7, 20, 50, 100, 200, 500]}
          commands={() => ["delete"]}
          rowCommands={phase2Commands}
          formatters={{
            mode_type: (row) => `${text(row.protocol)} ${text(row.mode)}`,
          }}
          requestHandler={(request) => ({
            ...request,
            ikeid: selected ?? "__not_found__",
          })}
          onResult={refresh}
          endpoints={{
            search: `${API}tunnel/search_phase2`,
            get: "",
            del: `${API}tunnel/del_phase2/`,
            toggle: `${API}tunnel/toggle_phase2/`,
          }}
        />
      </Paper>
      <Paper sx={{ p: 2 }}>
        <FormControlLabel
          control={
            <Checkbox
              checked={status.enabled === true}
              onChange={() => void toggleIpsec()}
            />
          }
          label={<strong>{t("Enable IPsec")}</strong>}
        />
      </Paper>
    </Stack>
  );
}
