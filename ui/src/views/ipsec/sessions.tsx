// views/OPNsense/IPsec/sessions.volt: VPN: IPsec: Status Overview. The phase 1 grid
// (`ipsec/sessions/search_phase1`, searched for the address's `#search=`), one row
// selected (the first after each load), each with Connect or Disconnect and a link to its
// log lines; the selected connection's phase 2 grid (`search_phase2` for its name, else
// "__not_found__"), shown while it is connected.
import CloseIcon from "@mui/icons-material/Close";
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import RadioButtonCheckedIcon from "@mui/icons-material/RadioButtonChecked";
import RadioButtonUncheckedIcon from "@mui/icons-material/RadioButtonUnchecked";
import SearchIcon from "@mui/icons-material/Search";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import IconButton from "@mui/material/IconButton";
import Paper from "@mui/material/Paper";
import Stack from "@mui/material/Stack";
import Tooltip from "@mui/material/Tooltip";
import Typography from "@mui/material/Typography";
import { useCallback, useRef, useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import type { GridColumn } from "../../forms/types";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row, SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { keyer } from "../../unique";
import { ServiceControl } from "../../service/ServiceControl";
import { hashParam } from "../firewall/rules_common";
import { gridOf, text } from "./grid";

export function IpsecSessions() {
  const t = useTranslations();
  const [selected, setSelected] = useState<{
    name: string;
    connected: boolean;
  }>();
  const [phase1, setPhase1] = useState(0);
  const [phase2, setPhase2] = useState(0);
  // One handler per phase 1 picked: a new one is a new search, and each phase 1 answer sets
  // the page's state.
  const phase1Name = selected?.name;
  const withPhase1 = useCallback(
    (request: SearchRequest) => ({
      ...request,
      id: phase1Name ?? "__not_found__",
    }),
    [phase1Name],
  );
  const [failure, setFailure] = useState<string>();
  // The phase 1 picked last, kept over the reloads its connect or disconnect makes
  // (26.7.10).
  const picked = useRef<string | undefined>(undefined);
  const select = (row: Row) => {
    picked.current = text(row.name);
    setSelected({ name: text(row.name), connected: row.connected === true });
    setPhase2((count) => count + 1);
  };
  const act = async (action: "connect" | "disconnect", name: string) => {
    try {
      await call<unknown>("POST", `/api/ipsec/sessions/${action}/${name}`, {});
    } catch (thrown: unknown) {
      setFailure(describe(thrown));
    }
    setPhase1((count) => count + 1);
  };
  const commands = (row: Row) => {
    const name = text(row.name);
    const connected = row.connected === true;
    const label = connected ? t("Disconnect") : t("Connect");
    return (
      <>
        <IconButton
          size="small"
          aria-label={t("Select")}
          aria-pressed={selected?.name === name}
          onClick={() => select(row)}
        >
          {selected?.name === name ? (
            <RadioButtonCheckedIcon fontSize="small" />
          ) : (
            <RadioButtonUncheckedIcon fontSize="small" />
          )}
        </IconButton>
        <Tooltip title={label}>
          <IconButton
            size="small"
            aria-label={label}
            onClick={() => void act(connected ? "disconnect" : "connect", name)}
          >
            {connected ? (
              <CloseIcon fontSize="small" />
            ) : (
              <PlayArrowIcon fontSize="small" />
            )}
          </IconButton>
        </Tooltip>
        <Tooltip title={t("Search Logs")}>
          <IconButton
            size="small"
            aria-label={t("Search Logs")}
            href={`/ui/diagnostics/log/core/ipsec#search=${encodeURIComponent(name)}`}
            target="_blank"
            rel="noopener noreferrer"
          >
            <SearchIcon fontSize="small" />
          </IconButton>
        </Tooltip>
      </>
    );
  };
  const addresses = (row: Row, column: GridColumn) => {
    const addressKey = keyer();
    return text(row[column["column-id"]])
      .split(",")
      .map((address) => <Box key={addressKey(address)}>{address}</Box>);
  };
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="ipsec" />
      </Stack>
      {failure && <Alert severity="error">{failure}</Alert>}
      <Paper sx={{ p: 2 }}>
        <Typography
          variant="subtitle1"
          sx={{ fontStyle: "italic", fontWeight: 800 }}
        >
          {t("Phase 1")}
        </Typography>
        <ModelGrid
          grid={gridOf("grid-phase1", [
            [
              "name",
              t("ID"),
              { sortable: "false", identifier: "true", visible: "false" },
            ],
            ["connected", t("Status"), { formatter: "status" }],
            ["phase1desc", t("Connection")],
            ["version", t("Version"), { formatter: "version", width: "8em" }],
            ["local-id", t("Local ID")],
            ["local-addrs", t("Local IP")],
            ["remote-id", t("Remote ID")],
            ["remote-addrs", t("Remote IP")],
            ["install-time", t("Time")],
            [
              "bytes-in",
              t("Bytes in"),
              { type: "numeric", formatter: "bytes" },
            ],
            [
              "bytes-out",
              t("Bytes out"),
              { type: "numeric", formatter: "bytes" },
            ],
            ["local-class", t("Local Auth"), { visible: "false" }],
            ["remote-class", t("Remote Auth"), { visible: "false" }],
          ])}
          datakey="name"
          select={false}
          reload={phase1}
          initialPhrase={hashParam("search")}
          commands={() => []}
          rowCommands={commands}
          formatters={{
            // 26.7.10: IKEv1 shown as deprecated.
            version: (row: Row) => {
              const version = text(row.version);
              return version === "1" ||
                version.toLowerCase().includes("ikev1") ? (
                <Typography
                  component="span"
                  variant="inherit"
                  color="warning.main"
                >
                  {t("IKEv1 (deprecated)")}
                </Typography>
              ) : (
                version
              );
            },
            status: (row: Row) =>
              row.connected === true ? (
                <PlayArrowIcon
                  fontSize="small"
                  color="success"
                  titleAccess={t("Connected")}
                />
              ) : (
                <CloseIcon
                  fontSize="small"
                  color="error"
                  titleAccess={t("Disconnected")}
                />
              ),
          }}
          onResult={(answer) => {
            const rows = answer.rows ?? [];
            const row =
              rows.find((found) => text(found.name) === picked.current) ??
              rows[0];
            if (row) select(row);
            else setSelected(undefined);
          }}
          endpoints={{ search: "/api/ipsec/sessions/search_phase1", get: "" }}
        />
      </Paper>
      <Paper sx={{ p: 2 }} hidden={!selected?.connected}>
        <Typography
          variant="subtitle1"
          sx={{ fontStyle: "italic", fontWeight: 800 }}
        >
          {t("Phase 2")}
        </Typography>
        <ModelGrid
          grid={gridOf("grid-phase2", [
            ["name", t("ID"), { sortable: "false", visible: "false" }],
            ["local-ts", t("Local subnets\t"), { formatter: "addresses" }],
            ["spi-in", t("spi-in")],
            ["spi-out", t("spi-out")],
            ["remote-ts", t("Remote subnets"), { formatter: "addresses" }],
            ["state", t("State")],
            ["install-time", t("Time")],
            [
              "bytes-in",
              t("Bytes in"),
              { type: "numeric", formatter: "bytes" },
            ],
            [
              "bytes-out",
              t("Bytes out"),
              { type: "numeric", formatter: "bytes" },
            ],
          ])}
          select={false}
          reload={phase2}
          formatters={{ addresses }}
          requestHandler={withPhase1}
          endpoints={{ search: "/api/ipsec/sessions/search_phase2", get: "" }}
        />
      </Paper>
    </Stack>
  );
}
