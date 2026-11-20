// views/OPNsense/Routing/configuration.volt: System: Gateways: Configuration, the gateways
// grid over the dialogEditGateway form, with Apply (`routing/settings/reconfigure`). As the
// view's formatters draw them: the active default gateway marked, the interface by its
// description, the family, the priority (defunct, upstream), dpinger's status as a coloured
// plug, and no delete for a dynamic (virtual) gateway. The toggle posts the state it sets;
// the monitor's options hide while monitoring is disabled; `#edit=<uuid>` opens a gateway.
import Alert from "@mui/material/Alert";
import Box from "@mui/material/Box";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import PowerIcon from "@mui/icons-material/Power";
import type { Shown } from "../../forms/FormBody";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid, type Command } from "../../grid/ModelGrid";
import type { Row } from "../../grid/search";
import { useTranslations } from "../../i18n";

const API = "/api/routing/settings/";

type PlugColour = "success" | "error" | "warning" | "disabled";

/** The view's `fa fa-plug text-<state>` classes as the plug's colour. */
export function plugColour(state: string): PlugColour {
  if (state.includes("success")) return "success";
  if (state.includes("danger")) return "error";
  if (state.includes("warning")) return "warning";
  return "disabled";
}

const text = (value: unknown) =>
  typeof value === "string" || typeof value === "number" ? String(value) : "";

/** `.monitor_opt` rows show only while monitoring is on. */
const monitorShown: Shown = (field, values) =>
  !(
    typeof field.style === "string" &&
    field.style.split(" ").includes("monitor_opt") &&
    values["gateway_item.monitor_disable"] === true
  );

export function RoutingConfiguration({ tab }: { tab: string }) {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Routing", "dialogEditGateway");
  const grid = useFormGrid(
    "OPNsense",
    "Routing",
    "dialogEditGateway",
    "dialogEditGateway",
  );
  const failed = [dialog, grid].find((found) => found instanceof Error);
  // `triggerEditFor: getUrlHash('edit')`
  const open = tab.startsWith("edit=") ? tab.slice("edit=".length) : undefined;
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
              title={t("Edit Gateway")}
              open={open}
              select={false}
              shown={monitorShown}
              apply="/api/routing/settings/reconfigure"
              toggled={(row: Row) => ({
                on: row.disabled !== true,
                value: row.disabled === true ? "1" : "0",
              })}
              commands={(row: Row): Command[] =>
                row.virtual === true
                  ? ["edit", "copy"]
                  : ["edit", "copy", "delete"]
              }
              formatters={{
                nameformatter: (row) => (
                  <span>
                    {text(row.name)}{" "}
                    {row.defaultgw === true && <strong>({t("active")})</strong>}
                  </span>
                ),
                interfaceformatter: (row) => text(row.interface_descr),
                protocolformatter: (row) =>
                  row.ipprotocol === "inet" ? "IPv4" : "IPv6",
                priorityformatter: (row) => (
                  <span>
                    {row.defunct === true ? t("defunct") : text(row.priority)}
                    {row.upstream === true && (
                      <>
                        {" "}
                        <small>({t("upstream")})</small>
                      </>
                    )}
                  </span>
                ),
                statusformatter: (row) => (
                  <Box
                    component="span"
                    title={text(row.status)}
                    sx={{ display: "inline-flex" }}
                  >
                    <PowerIcon
                      fontSize="small"
                      color={plugColour(text(row.label_class))}
                    />
                  </Box>
                ),
                descriptionFormatter: (row) => text(row.descr),
              }}
              endpoints={{
                search: `${API}search_gateway/`,
                get: `${API}get_gateway/`,
                set: `${API}set_gateway/`,
                add: `${API}add_gateway/`,
                del: `${API}del_gateway/`,
                toggle: `${API}toggle_gateway/`,
              }}
            />
          )}
    </Stack>
  );
}
