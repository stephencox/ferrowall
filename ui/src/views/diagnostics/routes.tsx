// views/OPNsense/Diagnostics/routes.volt: the route table from
// `diagnostics/interface/get_routes`, paged, sorted and searched here; a route removed
// after asking (`del_route` with its family, destination and gateway: the table read again
// when it was found, a dialog saying so when not), and Refresh reading the table again,
// with names resolved when asked.
import DeleteIcon from "@mui/icons-material/Delete";
import RefreshIcon from "@mui/icons-material/Refresh";
import Button from "@mui/material/Button";
import Checkbox from "@mui/material/Checkbox";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import FormControlLabel from "@mui/material/FormControlLabel";
import IconButton from "@mui/material/IconButton";
import Stack from "@mui/material/Stack";
import Tooltip from "@mui/material/Tooltip";
import Typography from "@mui/material/Typography";
import { useCallback, useEffect, useId, useState } from "react";
import { call } from "../../api";
import type { FormGrid } from "../../forms/types";
import { localSearch } from "../../grid/local";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row, type SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";

function routesGrid(t: (text: string) => string): FormGrid {
  const column = (id: string, label: string) => ({
    "column-id": id,
    label,
    type: "string",
    visible: "true",
    sortable: "true",
    identifier: "false",
  });
  return {
    edit_dialog_id: "",
    table_id: "grid-routes",
    fields: [
      { ...column("id", t("ID")), visible: "false", identifier: "true" },
      column("proto", t("Proto")),
      column("destination", t("Destination")),
      column("gateway", t("Gateway")),
      column("flags", t("Flags")),
      column("use", t("Use")),
      column("mtu", t("MTU")),
      column("netif", t("Netif")),
      column("intf_description", t("Netif (name)")),
      column("expire", t("Expire")),
      {
        ...column("commands", t("Action")),
        sortable: "false",
        formatter: "commands",
      },
    ],
  };
}

/** One reading of the table: whether names were asked for when it was asked. */
interface Reading {
  resolve: boolean;
  count: number;
}

export function DiagnosticsRoutes() {
  const t = useTranslations();
  const titleId = useId();
  const [routes, setRoutes] = useState<Row[]>([]);
  const [resolve, setResolve] = useState(false);
  // Refresh (and a delete) read the table with the option as it is then.
  const [reading, setReading] = useState<Reading>({ resolve: false, count: 0 });
  const [removing, setRemoving] = useState<string>();
  const [failed, setFailed] = useState(false);
  const failedId = useId();
  useEffect(() => {
    call<Row[]>(
      "GET",
      `/api/diagnostics/interface/get_routes/?resolve=${reading.resolve ? "yes" : ""}`,
    ).then(
      (found) => setRoutes(Array.isArray(found) ? found : []),
      () => setRoutes([]),
    );
  }, [reading]);
  const update = () =>
    setReading((before) => ({ resolve, count: before.count + 1 }));
  const source = useCallback(
    (request: SearchRequest) => Promise.resolve(localSearch(routes, request)),
    [routes],
  );
  const remove = async (id: string) => {
    const [family, destination, gateway] = id.split(",");
    try {
      const answer = await call<{ message?: string }>(
        "POST",
        "/api/diagnostics/interface/del_route/",
        { family, destination, gateway },
      );
      if (answer.message === "found") update();
      else setFailed(true);
    } finally {
      setRemoving(undefined);
    }
  };
  const commands = (row: Row) => (
    <Tooltip title={t("Delete")}>
      <IconButton
        size="small"
        aria-label={t("Delete")}
        onClick={() => setRemoving(shownValue(row, "id"))}
      >
        <DeleteIcon fontSize="small" />
      </IconButton>
    </Tooltip>
  );
  return (
    <Stack spacing={2}>
      <ModelGrid
        grid={routesGrid(t)}
        select={false}
        source={source}
        formatters={{ commands }}
        endpoints={{ search: "", get: "" }}
      />
      <Stack direction="row" sx={{ alignItems: "center", gap: 2 }}>
        <FormControlLabel
          control={
            <Checkbox
              checked={resolve}
              onChange={(event) => setResolve(event.target.checked)}
            />
          }
          label={<strong>{t("Name resolution")}</strong>}
        />
        <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }}>
          {t(
            "Enable this to attempt to resolve names when displaying the tables. By enabling name resolution, the query may take longer.",
          )}
        </Typography>
        <Button variant="outlined" startIcon={<RefreshIcon />} onClick={update}>
          {t("Refresh")}
        </Button>
      </Stack>
      <Dialog open={removing !== undefined} aria-labelledby={titleId}>
        <DialogTitle id={titleId}>
          {`${t("Remove static route")} (${removing ?? ""})`}
        </DialogTitle>
        <DialogContent>
          {t(
            "Are you sure you want to remove this route? Proceeding may lead to loss of connectivity.",
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRemoving(undefined)}>{t("No")}</Button>
          <Button
            color="error"
            variant="contained"
            onClick={() => removing && void remove(removing)}
          >
            {t("Yes")}
          </Button>
        </DialogActions>
      </Dialog>
      <Dialog open={failed} aria-labelledby={failedId}>
        <DialogTitle id={failedId}>{t("Route removal failed")}</DialogTitle>
        <DialogContent>
          {t(
            "The route was either not found or the kernel refused to delete it.",
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setFailed(false)}>{t("Close")}</Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
