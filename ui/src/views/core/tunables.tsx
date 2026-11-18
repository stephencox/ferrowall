// views/OPNsense/Core/tunables.volt: the tunables grid over Core's `tunable` form, the
// stored ones and OPNsense's defaults (TunableField), with the page's own formatters: the
// type by name, an empty value shown as its default, and the defaults (keyed by an md5, no
// dashes) only edited, never deleted. "Reset all tunables to default" asks first, then
// `core/tunables/reset` and the grid again; Apply is `core/tunables/reconfigure`.
import DeleteForeverIcon from "@mui/icons-material/DeleteForever";
import Alert from "@mui/material/Alert";
import Button from "@mui/material/Button";
import Dialog from "@mui/material/Dialog";
import DialogActions from "@mui/material/DialogActions";
import DialogContent from "@mui/material/DialogContent";
import DialogTitle from "@mui/material/DialogTitle";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Stack from "@mui/material/Stack";
import Tooltip from "@mui/material/Tooltip";
import { useId, useState } from "react";
import { call } from "../../api";
import { describe } from "../../forms/describe";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid, type Command } from "../../grid/ModelGrid";
import { shownValue, type Row } from "../../grid/search";
import { useTranslations } from "../../i18n";

export function CoreTunables() {
  const t = useTranslations();
  const titleId = useId();
  const dialog = useForm("OPNsense", "Core", "tunable");
  const grid = useFormGrid("OPNsense", "Core", "tunable", "tunable");
  const failed = [dialog, grid].find((found) => found instanceof Error);
  const [asking, setAsking] = useState(false);
  const [reload, setReload] = useState(0);
  const [failure, setFailure] = useState<string>();

  const reset = async () => {
    try {
      await call<unknown>("POST", "/api/core/tunables/reset", {});
    } catch (error: unknown) {
      setFailure(describe(error));
    } finally {
      setAsking(false);
      setReload((count) => count + 1);
    }
  };
  const formatters = {
    tunable_type: (row: Row) => {
      switch (shownValue(row, "type")) {
        case "w":
          return t("runtime");
        case "t":
          return t("boot-time");
        case "y":
          return t("read-only");
        default:
          return t("environment");
      }
    },
    tunable_value: (row: Row) => {
      const value = shownValue(row, "value");
      return value.length ? value : shownValue(row, "default_value");
    },
  };
  // Stored items can be edited or removed; a default is edited, which stores it.
  const commands = (row: Row): Command[] =>
    shownValue(row, "uuid").includes("-") ? ["edit", "delete"] : ["edit"];
  const label = t("Reset all tunables to default");

  return (
    <Stack spacing={2}>
      {failed instanceof Error && (
        <Alert severity="error">{failed.message}</Alert>
      )}
      {failure && <Alert severity="error">{failure}</Alert>}
      {!dialog || !grid
        ? !failed && <LinearProgress />
        : !(dialog instanceof Error) &&
          !(grid instanceof Error) && (
            <ModelGrid
              grid={grid}
              dialog={dialog}
              title={t("Edit Tunable")}
              apply="/api/core/tunables/reconfigure"
              formatters={formatters}
              commands={commands}
              reload={reload}
              actions={
                <Tooltip title={label}>
                  <IconButton
                    color="error"
                    aria-label={label}
                    onClick={() => setAsking(true)}
                  >
                    <DeleteForeverIcon />
                  </IconButton>
                </Tooltip>
              }
              endpoints={{
                search: "/api/core/tunables/search_item/",
                get: "/api/core/tunables/get_item/",
                set: "/api/core/tunables/set_item/",
                add: "/api/core/tunables/add_item/",
                del: "/api/core/tunables/del_item/",
              }}
            />
          )}
      <Dialog open={asking} aria-labelledby={titleId}>
        <DialogTitle id={titleId}>{t("Tunable")}</DialogTitle>
        <DialogContent>
          {t(
            "Are you sure you want to reset all tunables back to factory defaults?",
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAsking(false)}>{t("No")}</Button>
          <Button
            color="error"
            variant="contained"
            onClick={() => void reset()}
          >
            {t("Yes")}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
