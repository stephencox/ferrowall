// views/OPNsense/Diagnostics/portprobe.volt: Interfaces: Diagnostics: Port Probe. A TCP
// connection test: the connection's message, and what the server sent back when asked to
// show it.
import ChevronRightIcon from "@mui/icons-material/ChevronRight";
import Alert from "@mui/material/Alert";
import Paper from "@mui/material/Paper";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import { useTranslations } from "../../i18n";
import { Tool } from "./tool";

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

function Results({ response }: { response: unknown }) {
  const t = useTranslations();
  const found = (response ?? {}) as { message?: unknown; payload?: unknown };
  return (
    <Paper variant="outlined">
      <Table size="small">
        <TableHead>
          <TableRow>
            <TableCell>{t("Response")}</TableCell>
          </TableRow>
          <TableRow>
            <TableCell>
              <ChevronRightIcon
                fontSize="small"
                sx={{ verticalAlign: "middle" }}
              />{" "}
              <span>{text(found.message)}</span>
            </TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {found.payload ? (
            <TableRow>
              <TableCell>{text(found.payload)}</TableCell>
            </TableRow>
          ) : null}
        </TableBody>
      </Table>
    </Paper>
  );
}

export function DiagnosticsPortprobe() {
  const t = useTranslations();
  return (
    <Tool
      form="portprobe"
      api="/api/diagnostics/portprobe/"
      label={t("Apply")}
      intro={
        <Alert severity="warning" icon={false}>
          {t(
            "This page allows you to perform a simple TCP connection test to determine if a host is up and accepting connections on a given port. This test does not function for UDP since there is no way to reliably determine if a UDP port accepts connections in this manner.",
          )}
          <br />
          {t(
            "No data is transmitted to the remote host during this test, it will only attempt to open a connection and optionally display the data sent back from the server.",
          )}
        </Alert>
      }
      render={(response) => <Results response={response} />}
    />
  );
}
