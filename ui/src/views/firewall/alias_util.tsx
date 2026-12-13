// views/OPNsense/Firewall/alias_util.volt: Firewall: Diagnostics: Aliases, a loaded pf table
// picked from `firewall/alias_util/aliases`, its entries (`list/<table>`) with a delete each,
// a flush after asking, a quick add, and "Find references" for an address (a match picked
// opens its table). indexAction()'s `$selected` isn't used by the view.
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
import List from "@mui/material/List";
import ListItemButton from "@mui/material/ListItemButton";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Stack from "@mui/material/Stack";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import DeleteIcon from "@mui/icons-material/Delete";
import { useEffect, useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import type { FormGrid, GridColumn } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { usePhone } from "../../phone";

const API = "/api/firewall/alias_util/";

function column(
  id: string,
  label: string,
  extra: Partial<GridColumn> = {},
): GridColumn {
  return {
    "column-id": id,
    label,
    type: "numeric",
    visible: "true",
    sortable: "true",
    identifier: "false",
    ...extra,
  };
}

/** The entries' columns, as the view's table head lists them. */
function grid(t: (text: string) => string): FormGrid {
  const hidden = { visible: "false" };
  return {
    edit_dialog_id: "",
    table_id: "alias_content",
    fields: [
      column("ip", t("IP Address"), { type: "string", identifier: "true" }),
      column("in_block_p", t("packets in (block)"), hidden),
      column("in_block_b", t("bytes in (block)"), hidden),
      column("in_pass_p", t("packets in (pass)")),
      column("in_pass_b", t("bytes in (pass)")),
      column("out_block_p", t("packets out (block)"), hidden),
      column("out_block_b", t("bytes out (block)"), hidden),
      column("out_pass_p", t("packets out (pass)")),
      column("out_pass_b", t("bytes out (pass)")),
    ],
  };
}

/** The "Find references" dialog: an address, and the aliases it is in. */
function References({
  onClose,
  onPick,
}: {
  onClose: () => void;
  onPick: (table: string) => void;
}) {
  const t = useTranslations();
  const phone = usePhone();
  const [ip, setIp] = useState("");
  const [busy, setBusy] = useState(false);
  const [answer, setAnswer] = useState<{
    status?: string;
    matches?: string[] | null;
  }>();
  const search = () => {
    setBusy(true);
    call<typeof answer>("POST", `${API}find_references`, { ip }).then(
      (found) => {
        setAnswer(found);
        setBusy(false);
      },
      (error: unknown) => {
        setAnswer({ status: describe(error) });
        setBusy(false);
      },
    );
  };
  let results = null;
  if (answer && answer.status !== "ok")
    results = (
      <Alert severity="warning">
        {t("Error while fetching matching aliases:")} {answer.status}
      </Alert>
    );
  else if (answer && !answer.matches?.length)
    results = <Alert severity="info">{t("No matches for this IP.")}</Alert>;
  else if (answer)
    results = (
      <List>
        {(answer.matches ?? []).map((table) => (
          <ListItemButton key={table} onClick={() => onPick(table)}>
            {table}
          </ListItemButton>
        ))}
      </List>
    );
  return (
    <Dialog
      fullScreen={phone}
      open
      onClose={onClose}
      aria-labelledby="find-references"
    >
      <DialogTitle id="find-references">{t("Find references")}</DialogTitle>
      <DialogContent>
        <Typography>
          {t("Enter an IP address to show in which aliases it is used.")}
        </Typography>
        <Stack direction="row" spacing={1} sx={{ my: 2 }}>
          <TextField
            size="small"
            value={ip}
            onChange={(event) => setIp(event.target.value)}
            slotProps={{ htmlInput: { "aria-label": t("IP address") } }}
          />
          <Button aria-label={t("Search")} disabled={busy} onClick={search}>
            {t("Search")}
          </Button>
        </Stack>
        {results}
      </DialogContent>
      <DialogActions>
        <Button variant="contained" onClick={onClose}>
          {t("Close")}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

export function FirewallAliasUtil() {
  const t = useTranslations();
  const [tables, setTables] = useState<string[]>();
  const [table, setTable] = useState("");
  const [address, setAddress] = useState("");
  const [reload, setReload] = useState(0);
  const [asking, setAsking] = useState(false);
  const [finding, setFinding] = useState(false);
  const [failure, setFailure] = useState<string>();

  useEffect(() => {
    call<string[] | null>("GET", `${API}aliases/`).then(
      (found) => {
        setTables(found ?? []);
        setTable((current) => current || (found?.[0] ?? ""));
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);

  if (failure) return <Alert severity="error">{failure}</Alert>;
  if (!tables) return <LinearProgress />;

  const act = (action: string, body: Record<string, string>) =>
    call("POST", `${API}${action}/${table}`, body).then(
      () => setReload((count) => count + 1),
      (error: unknown) => setFailure(describe(error)),
    );
  return (
    <Stack spacing={2}>
      <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
        <FormControl size="small">
          <InputLabel shrink htmlFor="tablename">
            {t("Table")}
          </InputLabel>
          <NativeSelect
            value={table}
            onChange={(event) => setTable(event.target.value)}
            input={<OutlinedInput label={t("Table")} notched />}
            inputProps={{ id: "tablename" }}
          >
            {tables.map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </NativeSelect>
        </FormControl>
        <Button onClick={() => setReload((count) => count + 1)}>
          {t("Refresh")}
        </Button>
        <Button onClick={() => setAsking(true)}>{t("Flush")}</Button>
        <TextField
          size="small"
          placeholder={t("Quick add address")}
          value={address}
          onChange={(event) => setAddress(event.target.value)}
        />
        <Button
          aria-label={t("Add")}
          onClick={() =>
            void act("add", { address }).then(() => setAddress(""))
          }
        >
          {t("Add")}
        </Button>
        <Button
          title={t("Look up which aliases match a certain IP address")}
          onClick={() => setFinding(true)}
        >
          {t("Find references")}
        </Button>
      </Stack>
      {table !== "" && (
        <ModelGrid
          key={table}
          grid={grid(t)}
          datakey="ip"
          reload={reload}
          select={false}
          rowCommands={(row: Row) => (
            <IconButton
              size="small"
              aria-label={t("Delete")}
              title={t("Delete")}
              onClick={() =>
                void act("delete", {
                  address: typeof row.ip === "string" ? row.ip : "",
                })
              }
            >
              <DeleteIcon fontSize="small" />
            </IconButton>
          )}
          endpoints={{ search: `${API}list/${table}`, get: "" }}
        />
      )}
      <Dialog
        open={asking}
        onClose={() => setAsking(false)}
        aria-labelledby="flush-table"
      >
        <DialogTitle id="flush-table">{t("Tables")}</DialogTitle>
        <DialogContent>
          {t("Do you really want to flush this table?")}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAsking(false)}>{t("No")}</Button>
          <Button
            color="error"
            onClick={() => void act("flush", {}).then(() => setAsking(false))}
          >
            {t("Yes")}
          </Button>
        </DialogActions>
      </Dialog>
      {finding && (
        <References
          onClose={() => setFinding(false)}
          onPick={(picked) => {
            setTable(picked);
            setFinding(false);
          }}
        />
      )}
    </Stack>
  );
}
