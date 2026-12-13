// views/OPNsense/Diagnostics/traceroute.volt: Interfaces: Diagnostics: Trace Route. Each hop
// with its AS, host, address and probes, under the tool's notice; its error after them.
import ChevronRightIcon from "@mui/icons-material/ChevronRight";
import Box from "@mui/material/Box";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import Typography from "@mui/material/Typography";
import { useTranslations } from "../../i18n";
import { usePhone } from "../../phone";
import { ListTable } from "../../table/ListTable";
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
  const phone = usePhone();
  const found = (response ?? {}) as {
    notice?: unknown;
    rows?: Hop[];
    error?: unknown;
  };
  // A hop is its TTL and the address that answered it.
  const hopKey = keyer();
  const notice = (
    <>
      <ChevronRightIcon fontSize="small" sx={{ verticalAlign: "middle" }} />{" "}
      <span>{text(found.notice)}</span>
    </>
  );
  return (
    <Paper variant={phone ? "elevation" : "outlined"} elevation={0}>
      <ListTable
        size="small"
        rows={Array.isArray(found.rows) ? found.rows : []}
        rowKey={(hop) => hopKey(`${text(hop.ttl)} ${text(hop.address)}`)}
        head={
          <>
            <TableRow>
              <TableCell colSpan={4}>{t("Response")}</TableCell>
            </TableRow>
            <TableRow>
              <TableCell colSpan={4}>{notice}</TableCell>
            </TableRow>
          </>
        }
        phoneHead={
          <Stack spacing={0.5} useFlexGap sx={{ px: 1, pt: 1 }}>
            <Typography variant="subtitle2">{t("Response")}</Typography>
            <Box sx={{ overflowWrap: "anywhere" }}>{notice}</Box>
          </Stack>
        }
        columns={[
          { id: "ttl", header: t("TTL"), cell: (hop) => text(hop.ttl) },
          { id: "as", header: t("AS#"), cell: (hop) => text(hop.AS) },
          { id: "host", header: t("Host"), cell: (hop) => text(hop.host) },
          {
            id: "address",
            header: t("Address"),
            cell: (hop) => text(hop.address),
          },
          {
            id: "probes",
            header: t("Probes"),
            cell: (hop) => text(hop.probes),
          },
        ]}
        tail={
          found.error
            ? [
                [
                  {
                    props: { colSpan: 5 },
                    node: (
                      <>
                        <ChevronRightIcon
                          fontSize="small"
                          sx={{ verticalAlign: "middle" }}
                        />{" "}
                        <span>{text(found.error)}</span>
                      </>
                    ),
                  },
                ],
              ]
            : undefined
        }
      />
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
