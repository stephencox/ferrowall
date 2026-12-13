// www/services_opendns.php: Services: OpenDNS, over /ferrowall/www/services_opendns.php: the
// switch, standalone mode, the account and the network, each with the stock page's help
// (shown with "full help"), Save, and Test/Update, which sends the form's account to
// OpenDNS through the server and lists the answer's lines (a check for each `good…` line,
// a cross for the rest). After a save its message; a refused one PHP's input errors.
import CheckIcon from "@mui/icons-material/Check";
import CloseIcon from "@mui/icons-material/Close";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import CircularProgress from "@mui/material/CircularProgress";
import FormControlLabel from "@mui/material/FormControlLabel";
import LinearProgress from "@mui/material/LinearProgress";
import Link from "@mui/material/Link";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Switch from "@mui/material/Switch";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableHead from "@mui/material/TableHead";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import Typography from "@mui/material/Typography";
import { useEffect, useState, type ReactNode } from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { useRequest } from "../request";
import { keyer } from "../unique";
import { InputErrors } from "./InputErrors";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_HEAD,
  STACKED_ROW,
  STACKED_TABLE,
  STICKY_SAVE,
  WRAP_HELP,
  stackedLabel,
} from "../table/stack";

const PAGE = "/ferrowall/www/services_opendns.php";

interface Data {
  pconfig: {
    enable?: boolean;
    standalone?: boolean;
    username?: string | null;
    password?: string | null;
    host?: string | null;
  };
}

interface Answer {
  result: "saved" | "failed" | "tested";
  savemsg?: string;
  failed_steps?: string[];
  input_errors?: string[];
  test_results?: string[];
}

interface Values {
  enable: boolean;
  standalone: boolean;
  username: string;
  password: string;
  host: string;
}

function values(data: Data): Values {
  const p = data.pconfig;
  return {
    enable: p.enable === true,
    standalone: p.standalone === true,
    username: p.username ?? "",
    password: p.password ?? "",
    host: p.host ?? "",
  };
}

/** The form as the stock page posts it: a ticked box as `yes`, an unticked one absent. */
export function form(current: Values, test: boolean): Record<string, string> {
  const body: Record<string, string> = {
    username: current.username,
    password: current.password,
    host: current.host,
  };
  if (current.enable) body.enable = "yes";
  if (current.standalone) body.standalone = "yes";
  if (test) body.test = "Test/Update";
  else body.submit = "Save";
  return body;
}

/** `sprintf()` of a message with its `%s` replaced by links, in order. */
function linked(message: string, links: ReactNode[]): ReactNode[] {
  return message
    .split("%s")
    .flatMap((part, index) =>
      index === 0 ? [part] : [links[index - 1], part],
    );
}

/** A message whose text between its two `%s` is a link. */
function wrapped(message: string, href: string): ReactNode[] {
  const [before = "", inside = "", after = ""] = message.split("%s");
  return [
    before,
    <Link key="link" href={href} target="_blank">
      {inside}
    </Link>,
    after,
  ];
}

function Row({
  title,
  help,
  showHelp,
  children,
}: {
  title: string;
  help?: ReactNode;
  showHelp: boolean;
  children: ReactNode;
}) {
  return (
    <TableRow sx={STACKED_ROW}>
      <TableCell sx={{ ...stackedLabel("22%"), verticalAlign: "top" }}>
        {title}
      </TableCell>
      <TableCell sx={STACKED_CELL}>
        {children}
        {help && showHelp && (
          <Typography variant="body2" color="text.secondary" sx={WRAP_HELP}>
            {help}
          </Typography>
        )}
      </TableCell>
    </TableRow>
  );
}

export function ServicesOpendns() {
  const t = useTranslations();
  const [data, setData] = useState<Data>();
  const [current, setCurrent] = useState<Values>();
  // The page, read again after a save.
  const [request, readAgain] = useRequest({ page: PAGE });
  const [busy, setBusy] = useState(false);
  const [showHelp, setShowHelp] = useState(false);
  const [answer, setAnswer] = useState<Answer>();
  const [failure, setFailure] = useState<string>();
  useEffect(() => {
    call<Data>("GET", request.page).then(
      (found) => {
        setData(found);
        setCurrent(values(found));
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, [request]);
  if (!data || !current)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );
  const send = async (test: boolean) => {
    setBusy(true);
    setFailure(undefined);
    try {
      const sent = await call<Answer>("POST", PAGE, form(current, test));
      setAnswer(sent);
      if (sent.result === "saved") readAgain();
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };
  const text = (name: "username" | "password" | "host", type = "text") => (
    <TextField
      size="small"
      type={type}
      autoComplete={type === "password" ? "new-password" : undefined}
      value={current[name]}
      slotProps={{ htmlInput: { "aria-label": name } }}
      onChange={(event) =>
        setCurrent({ ...current, [name]: event.target.value })
      }
    />
  );
  const results = (answer?.test_results ?? []).filter(
    (line) => line.length > 0,
  );
  const resultKey = keyer();
  return (
    <Stack spacing={2}>
      {(answer?.input_errors ?? []).length > 0 && (
        <InputErrors errors={answer?.input_errors ?? []} />
      )}
      {answer?.result === "saved" && answer.savemsg && (
        <Alert severity="info">{answer.savemsg}</Alert>
      )}
      {answer?.result === "saved" && (answer.failed_steps ?? []).length > 0 && (
        <Alert severity="warning">
          {(answer.failed_steps ?? []).join(", ")}
        </Alert>
      )}
      {failure && <Alert severity="error">{failure}</Alert>}
      <Paper variant="outlined">
        <Table sx={STACKED_TABLE} size="small">
          <TableHead sx={STACKED_HEAD}>
            <TableRow sx={STACKED_ROW}>
              <TableCell sx={stackedLabel("22%")}>
                <Typography component="strong" sx={{ fontWeight: 600 }}>
                  {t("OpenDNS Setup")}
                </Typography>
              </TableCell>
              <TableCell align="right" sx={STACKED_CELL}>
                <FormControlLabel
                  label={t("full help")}
                  labelPlacement="start"
                  control={
                    <Switch
                      size="small"
                      checked={showHelp}
                      onChange={(event) => setShowHelp(event.target.checked)}
                    />
                  }
                />
              </TableCell>
            </TableRow>
          </TableHead>
          <TableBody sx={STACKED_BODY}>
            <Row
              title={t("Enable")}
              showHelp={showHelp}
              help={linked(
                t(
                  "Enabling the OpenDNS service will overwrite DNS servers configured via the General Setup page as well as ignore any DNS servers learned by DHCP/PPP on WAN and use the DNS servers from %s instead.",
                ),
                [
                  <Link
                    key="opendns"
                    href="https://www.opendns.com/"
                    target="_blank"
                  >
                    OpenDNS.com
                  </Link>,
                ],
              )}
            >
              <FormControlLabel
                label={t("Filter DNS requests using OpenDNS")}
                control={
                  <Checkbox
                    checked={current.enable}
                    onChange={(event) =>
                      setCurrent({ ...current, enable: event.target.checked })
                    }
                  />
                }
              />
            </Row>
            <Row
              title={t("Standalone")}
              showHelp={showHelp}
              help={t(
                "Enable this mode when the OpenDNS servers are used by a different network component but the periodic update behaviour is still desired.",
              )}
            >
              <FormControlLabel
                label={t("Do not alter system DNS server settings")}
                control={
                  <Checkbox
                    checked={current.standalone}
                    onChange={(event) =>
                      setCurrent({
                        ...current,
                        standalone: event.target.checked,
                      })
                    }
                  />
                }
              />
            </Row>
            <Row
              title={t("Username")}
              showHelp={showHelp}
              help={t(
                "Signon Username to log into your OpenDNS dashboard. It is used to automatically update the IP address of the registered network.",
              )}
            >
              {text("username")}
            </Row>
            <Row title={t("Password")} showHelp={showHelp}>
              {text("password", "password")}
            </Row>
            <Row
              title={t("Network")}
              showHelp={showHelp}
              help={wrapped(
                t(
                  "Enter the network name configured on the %sNetworks Dashboard of OpenDNS%s under 'Manage your networks'. Used to update the node's IP address whenever the WAN interface changes its IP address.",
                ),
                "https://www.opendns.com/dashboard/networks/",
              )}
            >
              {text("host")}
            </Row>
            {answer?.result === "tested" && (
              <Row title={t("Test result")} showHelp={false}>
                {results.map((line) => (
                  <Stack
                    key={resultKey(line)}
                    direction="row"
                    spacing={0.5}
                    sx={{ alignItems: "center" }}
                  >
                    {line.startsWith("good") ? (
                      <CheckIcon fontSize="small" color="success" />
                    ) : (
                      <CloseIcon fontSize="small" color="error" />
                    )}
                    <Typography variant="body2">{line}</Typography>
                  </Stack>
                ))}
              </Row>
            )}
            <TableRow sx={{ ...STACKED_ROW, ...STICKY_SAVE }}>
              <TableCell sx={{ display: { xs: "none", md: "table-cell" } }} />
              <TableCell sx={STACKED_CELL}>
                <Stack direction="row" spacing={1}>
                  <Button
                    variant="contained"
                    disabled={busy}
                    onClick={() => void send(false)}
                    endIcon={busy ? <CircularProgress size={16} /> : null}
                  >
                    {t("Save")}
                  </Button>
                  <Button
                    variant="contained"
                    disabled={busy}
                    onClick={() => void send(true)}
                  >
                    {t("Test/Update")}
                  </Button>
                </Stack>
              </TableCell>
            </TableRow>
          </TableBody>
        </Table>
      </Paper>
      <Box />
    </Stack>
  );
}
