// views/OPNsense/Diagnostics/traceroute.volt: Interfaces: Diagnostics: Trace Route. Each hop
// with its AS, host, address and probes, under the tool's notice; its error after them.
import ChevronRightIcon from "@mui/icons-material/ChevronRight";
import Paper from "@mui/material/Paper";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import { useTranslations } from "../../i18n";
import { keyer } from "../../unique";
import { Tool } from "./tool";

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

interface Hop {
  ttl?: unknown;
  AS?: unknown;
  host?: unknown;
  address?: unknown;
  probes?: unknown;
}

function Results({ response }: { response: unknown }) {
  const t = useTranslations();
  const found = (response ?? {}) as {
    notice?: unknown;
    rows?: Hop[];
    error?: unknown;
  };
  // A hop is its TTL and the address that answered it.
  const hopKey = keyer();
  return (
    <Paper variant="outlined">
      <Table size="small">
        <TableHead>
          <TableRow>
            <TableCell colSpan={4}>{t("Response")}</TableCell>
          </TableRow>
          <TableRow>
            <TableCell colSpan={4}>
              <ChevronRightIcon
                fontSize="small"
                sx={{ verticalAlign: "middle" }}
              />{" "}
              <span>{text(found.notice)}</span>
            </TableCell>
          </TableRow>
          <TableRow>
            <TableCell>{t("TTL")}</TableCell>
            <TableCell>{t("AS#")}</TableCell>
            <TableCell>{t("Host")}</TableCell>
            <TableCell>{t("Address")}</TableCell>
            <TableCell>{t("Probes")}</TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {(Array.isArray(found.rows) ? found.rows : []).map((hop) => (
            <TableRow key={hopKey(`${text(hop.ttl)} ${text(hop.address)}`)}>
              <TableCell>{text(hop.ttl)}</TableCell>
              <TableCell>{text(hop.AS)}</TableCell>
              <TableCell>{text(hop.host)}</TableCell>
              <TableCell>{text(hop.address)}</TableCell>
              <TableCell>{text(hop.probes)}</TableCell>
            </TableRow>
          ))}
          {found.error ? (
            <TableRow>
              <TableCell colSpan={5}>
                <ChevronRightIcon
                  fontSize="small"
                  sx={{ verticalAlign: "middle" }}
                />{" "}
                <span>{text(found.error)}</span>
              </TableCell>
            </TableRow>
          ) : null}
        </TableBody>
      </Table>
    </Paper>
  );
}

export function DiagnosticsTraceroute() {
  const t = useTranslations();
  return (
    <Tool
      form="traceroute"
      api="/api/diagnostics/traceroute/"
      label={t("Start")}
      render={(response) => <Results response={response} />}
    />
  );
}
