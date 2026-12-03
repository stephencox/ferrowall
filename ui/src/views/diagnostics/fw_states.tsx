// views/OPNsense/Diagnostics/fw_states.volt: Firewall: Diagnostics: States. The state table
// (`query_states`), narrowed by a rule picked from `list_rule_ids` (the page's hash picks
// one at first), each state dropped (`del_state/<id>`) after asking, the matching states
// killed (`kill_states`, offered once a phrase or rule narrows them), and the Actions tab's
// resets of the state table and of source tracking, each asked first.
import ArrowBackIcon from "@mui/icons-material/ArrowBack";
import ArrowForwardIcon from "@mui/icons-material/ArrowForward";
import DeleteIcon from "@mui/icons-material/Delete";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControl from "@mui/material/FormControl";
import IconButton from "@mui/material/IconButton";
import Link from "@mui/material/Link";
import NativeSelect from "@mui/material/NativeSelect";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import Typography from "@mui/material/Typography";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { call } from "../../api";
import type { FormGrid, GridColumn } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row, SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";

const API = "/api/diagnostics/firewall/";

export function column(
  id: string,
  label: string,
  extra: Partial<GridColumn> = {},
): GridColumn {
  return {
    "column-id": id,
    label,
    type: "string",
    visible: "true",
    sortable: "true",
    identifier: "false",
    ...extra,
  };
}

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

/** The views' own formatters: the rule linked to its lookup, the direction as an arrow,
 * and an address with its port (an IPv6 one's in brackets). */
export function stateFormatters(
  t: (text: string) => string,
): Record<string, (row: Row, column: GridColumn) => ReactNode> {
  return {
    rule: (row, { "column-id": id }) =>
      text(row.label) !== "" ? (
        <Link
          target="_blank"
          href={`/ui/diagnostics/firewall/rule_lookup?rid=${text(row.label)}`}
        >
          {text(row[id])}
        </Link>
      ) : (
        text(row[id])
      ),
    direction: (row, { "column-id": id }) =>
      row[id] === "out" ? (
        <ArrowBackIcon fontSize="small" titleAccess={t("out")} />
      ) : (
        <ArrowForwardIcon fontSize="small" titleAccess={t("in")} />
      ),
    address: (row, { "column-id": id }) => {
      const address = text(row[`${id}_addr`]);
      if (address === "") return "";
      const port = text(row[`${id}_port`]);
      return address.includes(":")
        ? `${address}:[${port}]`
        : `${address}:${port}`;
    },
  };
}

/** The rule picker: "Select rule" and the running rules, the page's hash picked at first. */
export function useRulePicker(t: (text: string) => string) {
  const [rules, setRules] = useState<{ id: string; descr: string }[]>();
  const [rule, setRule] = useState("");
  useEffect(() => {
    call<{ items?: { id: string; descr: string }[] }>(
      "GET",
      `${API}list_rule_ids`,
    ).then(
      (found) => {
        if (!found.items) return;
        setRules(found.items);
        const initial = window.location.hash.slice(1);
        if (initial) setRule(initial);
      },
      () => undefined,
    );
  }, []);
  const requestHandler = useCallback(
    (request: SearchRequest) =>
      rule !== "" ? { ...request, ruleid: rule } : { ...request },
    [rule],
  );
  const picker = rules && (
    <FormControl size="small">
      <NativeSelect
        value={rule}
        onChange={(event) => setRule(event.target.value)}
        inputProps={{ "aria-label": t("Select rule") }}
      >
        <option value="">{t("Select rule")}</option>
        {rules.map((item) => (
          <option key={item.id} value={item.id}>
            {item.descr}
          </option>
        ))}
      </NativeSelect>
    </FormControl>
  );
  return { rule, picker, requestHandler };
}

function grid(t: (text: string) => string): FormGrid {
  return {
    edit_dialog_id: "",
    table_id: "grid-states",
    fields: [
      column("id", t("state id"), {
        sortable: "false",
        identifier: "true",
        visible: "false",
      }),
      column("interface", t("Int"), { width: "6em" }),
      column("direction", t("Dir"), { width: "4em", formatter: "direction" }),
      column("proto", t("Proto"), { width: "6em" }),
      column("src", t("Source"), { formatter: "address", sortable: "false" }),
      column("nat", t("Nat"), { formatter: "address", sortable: "false" }),
      column("dst", t("Destination"), {
        formatter: "address",
        sortable: "false",
      }),
      column("gateway", t("Gateway"), { sortable: "false" }),
      column("state", t("State")),
      column("descr", t("Rule"), { formatter: "rule" }),
    ],
  };
}

/** A question with its two answers; `onYes` runs, then the question closes. */
function Ask({
  title,
  children,
  no,
  yes,
  onClose,
  onYes,
}: {
  title: string;
  children: ReactNode;
  no: string;
  yes: string;
  onClose: () => void;
  onYes: () => Promise<unknown>;
}) {
  return (
    <Dialog open onClose={onClose} aria-labelledby="ask-title">
      <DialogTitle id="ask-title">{title}</DialogTitle>
      <DialogContent>{children}</DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{no}</Button>
        <Button color="error" onClick={() => void onYes().finally(onClose)}>
          {yes}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

export function DiagnosticsFwStates() {
  const t = useTranslations();
  const { rule, picker, requestHandler } = useRulePicker(t);
  const [tab, setTab] = useState(0);
  const [phrase, setPhrase] = useState("");
  const [reload, setReload] = useState(0);
  const [asking, setAsking] = useState<
    "drop" | "kill" | "states" | "sources"
  >();
  const [dropping, setDropping] = useState("");
  const again = () => setReload((count) => count + 1);
  const post = (url: string, body: Record<string, string> = {}) =>
    call<unknown>("POST", url, body).catch(() => undefined);
  const close = () => setAsking(undefined);

  const statetable = (
    <>
      <Typography>
        {t(
          "Resetting the state tables will remove all entries from the corresponding tables. This means that all open connections will be broken and will have to be re-established. This may be necessary after making substantial changes to the firewall and/or NAT rules, especially if there are IP protocol mappings (e.g. for PPTP or IPv6) with open connections.",
        )}
      </Typography>
      <Typography>
        {t(
          "The firewall will normally leave the state tables intact when changing rules.",
        )}
      </Typography>
      <Typography>
        {t(
          'Note: If you reset the firewall state table, the browser session may appear to be hung after clicking "Reset". Simply refresh the page to continue.',
        )}
      </Typography>
    </>
  );
  const sourcetracking = (
    <>
      <Typography sx={{ mb: 2 }}>
        {t(
          'Resetting the source tracking table will remove all source/destination associations. This means that the "sticky" source/destination association will be cleared for all clients.',
        )}
      </Typography>
      <Typography>
        {t(
          "This does not clear active connection states, only source tracking.",
        )}
      </Typography>
    </>
  );

  return (
    <Stack spacing={2}>
      <Tabs value={tab} onChange={(_, value: number) => setTab(value)}>
        <Tab label={t("States")} />
        <Tab label={t("Actions")} />
      </Tabs>
      <Box hidden={tab !== 0}>
        <ModelGrid
          grid={grid(t)}
          datakey="id"
          reload={reload}
          endpoints={{
            search: `${API}query_states`,
            get: "",
            del: `${API}del_state/`,
          }}
          commands={() => []}
          formatters={stateFormatters(t)}
          requestHandler={requestHandler}
          onPhrase={setPhrase}
          actions={
            <Stack direction="row" spacing={1}>
              {picker}
              {(phrase !== "" || rule !== "") && (
                <Button
                  color="error"
                  variant="contained"
                  title={t("kill all matched states")}
                  aria-label={t("kill all matched states")}
                  onClick={() => setAsking("kill")}
                >
                  <DeleteIcon fontSize="small" />
                </Button>
              )}
            </Stack>
          }
          rowCommands={(row: Row) => (
            <IconButton
              size="small"
              aria-label={t("Drop")}
              title={t("Drop")}
              onClick={() => {
                setDropping(text(row.id));
                setAsking("drop");
              }}
            >
              <DeleteIcon fontSize="small" />
            </IconButton>
          )}
        />
      </Box>
      <Box hidden={tab !== 1}>
        <Stack spacing={1} sx={{ alignItems: "flex-start" }}>
          <Typography variant="subtitle2">{t("Action")}</Typography>
          <Button
            variant="contained"
            startIcon={<DeleteIcon />}
            onClick={() => setAsking("states")}
          >
            {t("Reset state table")}
          </Button>
          <Button
            variant="contained"
            startIcon={<DeleteIcon />}
            onClick={() => setAsking("sources")}
          >
            {t("Reset source tracking")}
          </Button>
        </Stack>
      </Box>
      {asking === "drop" && (
        <Ask
          title={t("Remove")}
          no={t("Cancel")}
          yes={t("Delete")}
          onClose={close}
          onYes={() => post(`${API}del_state/${dropping}`).then(again)}
        >
          {t("Remove selected item(s)?")}
        </Ask>
      )}
      {asking === "kill" && (
        <Ask
          title={t("Delete all filtered states")}
          no={t("No")}
          yes={t("Yes")}
          onClose={close}
          onYes={() =>
            post(`${API}kill_states/`, {
              filter: phrase,
              ...(rule !== "" ? { ruleid: rule } : {}),
            }).then(again)
          }
        >
          {t(
            "Are you sure you do want to kill all states matching the provided search criteria?",
          )}
        </Ask>
      )}
      {asking === "states" && (
        <Ask
          title={t("Reset state table")}
          no={t("Close")}
          yes={t("Reset")}
          onClose={close}
          onYes={() => post(`${API}flush_states/`)}
        >
          {statetable}
        </Ask>
      )}
      {asking === "sources" && (
        <Ask
          title={t("Reset source tracking")}
          no={t("Close")}
          yes={t("Reset")}
          onClose={close}
          onYes={() => post(`${API}flush_sources/`)}
        >
          {sourcetracking}
        </Ask>
      )}
    </Stack>
  );
}
