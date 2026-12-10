// www/status_wireless.php: a wireless interface's nearby access points or ad-hoc peers, and
// its associated stations, as the page lists them from ifconfig. Rescan asks for a scan and
// comes back, as the page's link does; without an interface the page goes to the dashboard.
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import LinearProgress from "@mui/material/LinearProgress";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableFooter from "@mui/material/TableFooter";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import Typography from "@mui/material/Typography";
import { useEffect, useState, type MouseEvent, type ReactNode } from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { navigate, useLocation } from "../navigation";
import { keyer } from "../unique";

const PAGE = "/ferrowall/www/status_wireless.php";

interface Data {
  if?: string;
  scan?: string[][];
  stations?: string[][];
  redirect?: string;
}

function Listing({
  title,
  columns,
  rows,
  action,
  footer,
}: {
  title: string;
  columns: string[];
  rows: string[][];
  action?: ReactNode;
  footer?: ReactNode;
}) {
  // A row is what it lists (a repeat numbered).
  const rowKey = keyer();
  return (
    <Paper variant="outlined">
      {/* The page's Rescan link sits in its heading. */}
      <Typography
        variant="h6"
        component="h3"
        sx={{ p: 2, display: "flex", justifyContent: "space-between" }}
      >
        {title}
        {action}
      </Typography>
      <Table size="small">
        <TableHead>
          <TableRow>
            {columns.map((column) => (
              <TableCell key={column}>{column}</TableCell>
            ))}
          </TableRow>
        </TableHead>
        <TableBody>
          {rows.map((row) => (
            <TableRow key={rowKey(row.join("\u0000"))}>
              {columns.map((column, at) => (
                <TableCell key={column}>{row[at] ?? ""}</TableCell>
              ))}
            </TableRow>
          ))}
        </TableBody>
        {footer && (
          <TableFooter>
            <TableRow>
              <TableCell colSpan={columns.length}>{footer}</TableCell>
            </TableRow>
          </TableFooter>
        )}
      </Table>
    </Paper>
  );
}

export function StatusWireless() {
  const t = useTranslations();
  const { path } = useLocation();
  const query = path.includes("?") ? path.slice(path.indexOf("?")) : "";
  const [data, setData] = useState<Data>();
  const [failure, setFailure] = useState<string>();

  useEffect(() => {
    call<Data>("GET", `${PAGE}${query}`).then(
      (found) => {
        if (found.redirect) navigate(found.redirect);
        else setData(found);
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, [query]);

  if (!data)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  const name = data.if ?? "";
  const rescan = `/status_wireless.php?if=${encodeURIComponent(name)}&rescanwifi=1`;
  return (
    <Stack spacing={2}>
      <Listing
        title={t("Nearby access points or ad-hoc peers")}
        columns={[
          t("SSID"),
          t("BSSID"),
          t("CHAN"),
          t("RATE"),
          t("RSSI"),
          t("INT"),
          t("CAPS"),
        ]}
        rows={data.scan ?? []}
        action={
          <Button
            size="small"
            variant="contained"
            href={rescan}
            onClick={(event: MouseEvent) => {
              event.preventDefault();
              navigate(rescan);
            }}
          >
            {t("Rescan")}
          </Button>
        }
      />
      <Listing
        title={t("Associated or ad-hoc peers")}
        columns={[
          t("ADDR"),
          t("AID"),
          t("CHAN"),
          t("RATE"),
          t("RSSI"),
          t("IDLE"),
          t("TXSEQ"),
          t("RXSEQ"),
          t("CAPS"),
          t("ERP"),
        ]}
        rows={data.stations ?? []}
        footer={
          <>
            <b>{t("Flags:")}</b>{" "}
            {t(
              "A = authorized, E = Extended Rate (802.11g), P = Power save mode",
            )}
            <br />
            <b>{t("Capabilities:")}</b>{" "}
            {t(
              "E = ESS (infrastructure mode), I = IBSS (ad-hoc mode), P = privacy (WEP/TKIP/AES), S = Short preamble, s = Short slot time",
            )}
          </>
        }
      />
    </Stack>
  );
}
