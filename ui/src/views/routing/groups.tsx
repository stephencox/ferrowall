// views/OPNsense/Routing/groups.volt: System: Gateways: Group, the groups grid over the
// dialogEditGatewayGroup form, with Apply (`routing/group_settings/reconfigure`). The
// `gateways` formatter draws each tier that has gateways, each gateway with its plug
// coloured by status and the status, loss, delay and deviation as its tooltip.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import Divider from "@mui/material/Divider";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Table from "@mui/material/Table";
import TableBody from "@mui/material/TableBody";
import TableCell from "@mui/material/TableCell";
import TableRow from "@mui/material/TableRow";
import Typography from "@mui/material/Typography";
import PowerIcon from "@mui/icons-material/Power";
import { Fragment } from "react";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { plugColour } from "./configuration";
import {
  STACKED_BODY,
  STACKED_CELL,
  STACKED_ROW,
  STACKED_TABLE,
  stackedLabel,
} from "../../table/stack";

const API = "/api/routing/group_settings/";

interface TierGateway {
  name?: string;
  label?: string;
  status_translated?: string;
  loss?: string;
  delay?: string;
  stddev?: string;
}

function Tiers({ row }: { row: Row }) {
  const t = useTranslations();
  const tiers =
    typeof row.gateways === "object" && row.gateways !== null
      ? Object.entries(row.gateways as Record<string, TierGateway[]>)
      : [];
  return (
    <Table sx={STACKED_TABLE} size="small">
      <TableBody sx={STACKED_BODY}>
        {tiers
          .filter(([, gateways]) => gateways.length > 0)
          .map(([tier, gateways]) => (
            <TableRow key={tier} sx={STACKED_ROW}>
              <TableCell
                component="th"
                sx={{ ...stackedLabel(), verticalAlign: "top" }}
              >
                {`Tier ${tier}`}
              </TableCell>
              <TableCell sx={STACKED_CELL}>
                {gateways.map((gateway, at) => (
                  <Fragment key={gateway.name ?? at}>
                    {at > 0 && <Divider sx={{ my: 0.5 }} />}
                    <Box
                      title={`${gateway.status_translated ?? ""} (${t("Loss")} ${gateway.loss ?? "~"} | ${t("Delay")} ${gateway.delay ?? "~"} | ${t("stddev")} ${gateway.stddev ?? "~"})`}
                      sx={{ display: "flex", alignItems: "center", gap: 0.5 }}
                    >
                      <PowerIcon
                        fontSize="small"
                        color={plugColour(`text-${gateway.label ?? ""}`)}
                      />
                      {gateway.name}
                    </Box>
                  </Fragment>
                ))}
              </TableCell>
            </TableRow>
          ))}
      </TableBody>
    </Table>
  );
}

export function RoutingGroups() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Routing", "dialogEditGatewayGroup");
  const grid = useFormGrid(
    "OPNsense",
    "Routing",
    "dialogEditGatewayGroup",
    "dialogEditGatewayGroup",
  );
  const failed = [dialog, grid].find((found) => found instanceof Error);
  return (
    <Stack spacing={2}>
      {failed instanceof Error && (
        <Alert severity="error">{failed.message}</Alert>
      )}
      {!dialog || !grid
        ? !failed && <LinearProgress />
        : !(dialog instanceof Error) &&
          !(grid instanceof Error) && (
            <ModelGrid
              grid={grid}
              dialog={dialog}
              title={t("Edit Gateway Group")}
              apply={`${API}reconfigure`}
              formatters={{ gateways: (row) => <Tiers row={row} /> }}
              endpoints={{
                search: `${API}search`,
                get: `${API}get/`,
                set: `${API}set/`,
                add: `${API}add/`,
                del: `${API}del/`,
              }}
            />
          )}
      <Typography variant="body2">
        {t(
          "Remember to use these Gateway Groups in firewall rules in order to enable load balancing, failover, or policy-based routing. Without rules directing traffic into the Gateway Groups, they will not be used.",
        )}
      </Typography>
    </Stack>
  );
}
