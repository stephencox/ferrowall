// views/OPNsense/Diagnostics/dns_diagnostics.volt: Interfaces: Diagnostics: DNS Lookup. The
// query's answers by record type, with the server asked and the time it took; a failed
// query in a dialog.
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import Paper from "@mui/material/Paper";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import Typography from "@mui/material/Typography";
import { Fragment, useState } from "react";
import { useTranslations } from "../../i18n";
import { usePhone } from "../../phone";
import { ListTable } from "../../table/ListTable";
import { keyer } from "../../unique";
import { Tool } from "./tool";

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

interface Answer {
  answers?: unknown[];
  server?: unknown;
  query_time?: unknown;
}

/** An answer's lines, a line break between them. */
function Lines({ lines }: { lines: string[] }) {
  const lineKey = keyer();
  return lines.map((line, at) => (
    <Fragment key={lineKey(line)}>
      {at > 0 && <br />}
      {line}
    </Fragment>
  ));
}

const answers = (entry: unknown) => {
  const { answers: found } = (entry ?? {}) as Answer;
  return Array.isArray(found) ? found.map(text) : [];
};

function Results({ response }: { response: unknown }) {
  const t = useTranslations();
  const phone = usePhone();
  const found = (response ?? {}) as Record<string, unknown>;
  const [failure, setFailure] = useState(
    found.error_message !== undefined ? text(found.error_message) : undefined,
  );
  if (found.error_message !== undefined)
    return (
      <Dialog
        open={failure !== undefined}
        onClose={() => setFailure(undefined)}
      >
        <DialogTitle>{t("Query failure")}</DialogTitle>
        <DialogContent>{failure}</DialogContent>
        <DialogActions>
          <Button color="warning" onClick={() => setFailure(undefined)}>
            {t("Close")}
          </Button>
        </DialogActions>
      </Dialog>
    );
  return (
    <Paper variant={phone ? "elevation" : "outlined"} elevation={0}>
      <ListTable
        size="small"
        rows={Object.entries(found)}
        rowKey={([type]) => type}
        head={
          <TableRow>
            <TableCell colSpan={4}>{t("Response")}</TableCell>
          </TableRow>
        }
        phoneHead={
          <Typography variant="subtitle2" sx={{ px: 1, pt: 1 }}>
            {t("Response")}
          </Typography>
        }
        columns={[
          { id: "type", header: t("Type"), cell: ([type]) => type },
          {
            id: "answer",
            header: t("Answer"),
            cell: ([, entry]) => <Lines lines={answers(entry)} />,
          },
          {
            id: "server",
            header: t("Server"),
            cell: ([, entry]) => text(((entry ?? {}) as Answer).server),
          },
          {
            id: "time",
            header: t("Query time"),
            cell: ([, entry]) => text(((entry ?? {}) as Answer).query_time),
          },
        ]}
      />
    </Paper>
  );
}

export function DiagnosticsDnsDiagnostics() {
  const t = useTranslations();
  return (
    <Tool
      form="dns_diagnostics"
      api="/api/diagnostics/dns_diagnostics/"
      label={t("Start")}
      render={(response) => <Results response={response} />}
    />
  );
}
