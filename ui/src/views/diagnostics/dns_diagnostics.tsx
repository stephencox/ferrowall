// views/OPNsense/Diagnostics/dns_diagnostics.volt: Interfaces: Diagnostics: DNS Lookup. The
// query's answers by record type, with the server asked and the time it took; a failed
// query in a dialog.
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import Paper from "@mui/material/Paper";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import { Fragment, useState } from "react";
import { useTranslations } from "../../i18n";
import { keyer } from "../../unique";
import { Tool } from "./tool";

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

interface Answer {
  answers?: unknown[];
  server?: unknown;
  query_time?: unknown;
}

function Results({ response }: { response: unknown }) {
  const t = useTranslations();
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
    <Paper variant="outlined">
      <Table size="small">
        <TableHead>
          <TableRow>
            <TableCell colSpan={4}>{t("Response")}</TableCell>
          </TableRow>
          <TableRow>
            <TableCell>{t("Type")}</TableCell>
            <TableCell>{t("Answer")}</TableCell>
            <TableCell>{t("Server")}</TableCell>
            <TableCell>{t("Query time")}</TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {Object.entries(found).map(([type, entry]) => {
            const answer = (entry ?? {}) as Answer;
            const lines = Array.isArray(answer.answers)
              ? answer.answers.map(text)
              : [];
            const lineKey = keyer();
            return (
              <TableRow key={type}>
                <TableCell>{type}</TableCell>
                <TableCell>
                  {lines.map((line, at) => (
                    <Fragment key={lineKey(line)}>
                      {at > 0 && <br />}
                      {line}
                    </Fragment>
                  ))}
                </TableCell>
                <TableCell>{text(answer.server)}</TableCell>
                <TableCell>{text(answer.query_time)}</TableCell>
              </TableRow>
            );
          })}
        </TableBody>
      </Table>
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
