// views/OPNsense/IPsec/spd.volt: VPN: IPsec: Security Policy Database. The Installed tab:
// the kernel's policies (`ipsec/spd/search`), each with its direction, its addresses with
// their ports, its tunnel endpoints and its tunnel's ikeid and reqid, and Drop (here
// Delete: `spd/delete`). The Manual tab: the manual SPD entries over dialogSPD (a legacy
// phase 2's, keyed `spd_…`, without commands), with Apply (`ipsec/service/reconfigure`).
import ArrowBackIcon from "@mui/icons-material/ArrowBack";
import ArrowForwardIcon from "@mui/icons-material/ArrowForward";
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Tab from "@mui/material/Tab";
import Tabs from "@mui/material/Tabs";
import { useState } from "react";
import type { GridColumn } from "../../forms/types";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid, type Command } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { ServiceControl } from "../../service/ServiceControl";
import { gridOf, text } from "./grid";
import { tunnelInfo } from "./tunnel_info";

const manualCommands = (row: Row): Command[] =>
  typeof row.uuid === "string" && row.uuid.includes("-")
    ? ["edit", "copy", "delete"]
    : [];

export function IpsecSpd() {
  const t = useTranslations();
  const [tab, setTab] = useState(0);
  const dialog = useForm("OPNsense", "IPsec", "dialogSPD");
  const grid = useFormGrid("OPNsense", "IPsec", "dialogSPD", "dialogSPD");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  const formatters = {
    direction: (row: Row) =>
      text(row.dir) === "out" ? (
        <ArrowBackIcon fontSize="small" titleAccess={t("out")} />
      ) : (
        <ArrowForwardIcon fontSize="small" titleAccess={t("in")} />
      ),
    address: (row: Row, column: GridColumn) => {
      const id = column["column-id"];
      const port = text(row[`${id}_port`]);
      return port ? `${text(row[id])}[${port}]` : text(row[id]);
    },
    tunnel: (row: Row, column: GridColumn) => {
      const value = row[column["column-id"]];
      return Array.isArray(value) ? value.map(text).join("->") : "";
    },
    tunnel_info: tunnelInfo,
  };
  return (
    <Stack spacing={2}>
      <Stack direction="row" sx={{ justifyContent: "flex-end" }}>
        <ServiceControl service="ipsec" />
      </Stack>
      <Tabs value={tab} onChange={(_, next: number) => setTab(next)}>
        <Tab label={t("Installed")} />
        <Tab label={t("Manual")} />
      </Tabs>
      <Box hidden={tab !== 0}>
        <ModelGrid
          grid={gridOf("grid-spd", [
            [
              "id",
              t("ID"),
              { identifier: "true", visible: "false", sortable: "false" },
            ],
            ["dir", t("Dir"), { formatter: "direction" }],
            ["src", t("Source"), { formatter: "address" }],
            ["dst", t("Destination"), { formatter: "address" }],
            ["upperspec", t("Upperspec"), { visible: "false" }],
            ["type", t("Type"), { visible: "false" }],
            [
              "src-dst",
              t("Tunnel endpoints"),
              { formatter: "tunnel", sortable: "false" },
            ],
            ["level", t("Level"), { visible: "false" }],
            ["ikeid", t("Ikeid"), { formatter: "tunnel_info" }],
            ["reqid", t("Reqid"), { formatter: "tunnel_info" }],
            ["proto", t("Protocol")],
            ["mode", t("Mode"), { visible: "false" }],
          ])}
          datakey="id"
          commands={() => ["delete"]}
          formatters={formatters}
          endpoints={{
            search: "/api/ipsec/spd/search",
            get: "",
            del: "/api/ipsec/spd/delete/",
          }}
        />
      </Box>
      <Box hidden={tab !== 1}>
        {failed instanceof Error ? (
          <Alert severity="error">{failed.message}</Alert>
        ) : !dialog ||
          !grid ||
          dialog instanceof Error ||
          grid instanceof Error ? (
          <LinearProgress />
        ) : (
          <ModelGrid
            grid={grid}
            dialog={dialog}
            title={t("Edit Manual SPD")}
            commands={manualCommands}
            endpoints={{
              search: "/api/ipsec/manual_spd/search/",
              get: "/api/ipsec/manual_spd/get/",
              add: "/api/ipsec/manual_spd/add/",
              set: "/api/ipsec/manual_spd/set/",
              del: "/api/ipsec/manual_spd/del/",
              toggle: "/api/ipsec/manual_spd/toggle/",
            }}
            apply="/api/ipsec/service/reconfigure"
          />
        )}
      </Box>
    </Stack>
  );
}
