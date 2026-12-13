// www/diag_authentication.php: System: Access: Tester, over
// /ferrowall/www/diag_authentication.php: a server, a username and a password; after a test
// the page's message (the user's groups, where they may go and from which networks, and
// what the server said about them) or its errors. The form keeps what was posted.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Button from "@mui/material/Button";
import FormControl from "@mui/material/FormControl";
import InputLabel from "@mui/material/InputLabel";
import LinearProgress from "@mui/material/LinearProgress";
import NativeSelect from "@mui/material/NativeSelect";
import OutlinedInput from "@mui/material/OutlinedInput";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import TextField from "@mui/material/TextField";
import {
  Fragment,
  useEffect,
  useId,
  useState,
  type ChangeEvent,
  type ReactNode,
} from "react";
import { call } from "../api";
import { describe } from "../forms/describe";
import { useTranslations } from "../i18n";
import { InputErrors } from "./InputErrors";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
  WRAP_HELP,
} from "../table/stack";

const PAGE = "/ferrowall/www/diag_authentication.php";

interface Tested {
  result: "tested";
  user: string;
  groups: string[];
  masks: [string, string[]][];
  properties: [string, string][];
}

interface Failed {
  result: "failed";
  input_errors: string[];
}

function Row({ title, children }: { title: string; children: ReactNode }) {
  return (
    <TableRow sx={STACKED_ROW}>
      <TableCell sx={stackedLabel("22%")}>{title}</TableCell>
      <TableCell sx={STACKED_CELL}>{children}</TableCell>
    </TableRow>
  );
}

/** The page's message after a test that passed. */
function Passed({ tested }: { tested: Tested }) {
  const t = useTranslations();
  return (
    <Alert severity="info" role="status">
      <Box>{`${t("User")}: ${tested.user} ${t("authenticated successfully.")}`}</Box>
      <Box sx={{ mt: 2 }}>
        <strong>{`${t("This user is a member of these groups")}: `}</strong>
      </Box>
      <Box>{tested.groups.join(" ")}</Box>
      <Box sx={{ mt: 2 }}>
        <strong>
          {`${t("May access the following locations, depending on source address")}:`}
        </strong>
      </Box>
      <Table size="small" sx={{ width: { xs: "100%", md: 700 } }}>
        <TableBody>
          <TableRow>
            <TableCell>{t("Uri")}</TableCell>
            <TableCell>{t("Networks")}</TableCell>
          </TableRow>
          {tested.masks.map(([mask, networks], index) => (
            <TableRow key={`${mask}-${String(index)}`}>
              <TableCell>{mask}</TableCell>
              <TableCell sx={WRAP_HELP}>{networks.join(",")}</TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
      {tested.properties.length > 0 && (
        <Box sx={{ mt: 2 }}>
          <Box>{`${t("Attributes received from server")}: `}</Box>
          {tested.properties.map(([name, value]) => {
            const [first, ...rest] = value.split("\n");
            return (
              <Box key={name}>
                {`${name} => ${first ?? ""}`}
                {rest.map((line, index) => (
                  <Fragment key={`${name}-${String(index)}`}>
                    <br />
                    <span>{line}</span>
                  </Fragment>
                ))}
              </Box>
            );
          })}
        </Box>
      )}
    </Alert>
  );
}

export function DiagAuthentication() {
  const t = useTranslations();
  const id = useId();
  const [servers, setServers] = useState<string[]>();
  const [authmode, setAuthmode] = useState("");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [answer, setAnswer] = useState<Tested | Failed>();
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string>();

  useEffect(() => {
    call<{ servers: string[] }>("GET", PAGE).then(
      (found) => {
        setServers(found.servers);
        setAuthmode(found.servers[0] ?? "");
      },
      (error: unknown) => setFailure(describe(error)),
    );
  }, []);

  if (!servers)
    return failure ? (
      <Alert severity="error">{failure}</Alert>
    ) : (
      <LinearProgress />
    );

  const test = async () => {
    setBusy(true);
    setFailure(undefined);
    setAnswer(undefined);
    try {
      setAnswer(
        await call<Tested | Failed>("POST", PAGE, {
          authmode,
          username,
          password,
          save: "Test",
        }),
      );
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Stack spacing={2}>
      {answer?.result === "tested" && <Passed tested={answer} />}
      {answer?.result === "failed" && (
        <InputErrors errors={answer.input_errors} />
      )}
      {failure && <Alert severity="error">{failure}</Alert>}
      {busy && <LinearProgress />}
      <Paper variant="outlined">
        <Table sx={STACKED_TABLE} size="small">
          <TableBody sx={STACKED_BODY}>
            <Row title={t("Authentication Server")}>
              <FormControl size="small" sx={{ minWidth: { xs: 0, md: 240 } }}>
                <InputLabel shrink htmlFor={id}>
                  {t("Authentication Server")}
                </InputLabel>
                <NativeSelect
                  value={authmode}
                  onChange={(event: ChangeEvent<HTMLSelectElement>) =>
                    setAuthmode(event.target.value)
                  }
                  input={
                    <OutlinedInput label={t("Authentication Server")} notched />
                  }
                  inputProps={{ id }}
                >
                  {servers.map((server) => (
                    <option key={server} value={server}>
                      {server}
                    </option>
                  ))}
                </NativeSelect>
              </FormControl>
            </Row>
            <Row title={t("Username")}>
              <TextField
                size="small"
                label={t("Username")}
                value={username}
                onChange={(event) => setUsername(event.target.value)}
              />
            </Row>
            <Row title={t("Password")}>
              <TextField
                size="small"
                type="password"
                autoComplete="new-password"
                label={t("Password")}
                value={password}
                onChange={(event) => setPassword(event.target.value)}
              />
            </Row>
            <Row title="">
              <Button
                variant="contained"
                disabled={busy}
                onClick={() => void test()}
              >
                {t("Test")}
              </Button>
            </Row>
          </TableBody>
        </Table>
      </Paper>
    </Stack>
  );
}
