// views/OPNsense/Core/snapshot.volt: when `core/snapshots/is_supported` says the root file
// system is ZFS, its boot environments over the `snapshot` form, each also activated
// (`core/snapshots/activate`); otherwise a word on why there are none.
import CheckIcon from "@mui/icons-material/Check";
import Alert from "@mui/material/Alert";
import IconButton from "@mui/material/IconButton";
import LinearProgress from "@mui/material/LinearProgress";
import Tooltip from "@mui/material/Tooltip";
import { useEffect, useState } from "react";
import { call } from "../../api";
import { useForm, useFormGrid } from "../../forms/useForm";
import { ModelGrid } from "../../grid/ModelGrid";
import { shownValue, type Row } from "../../grid/search";
import { useTranslations } from "../../i18n";

/** moment.unix(…).local().format('YYYY-MM-DD HH:mm'). */
function localTime(seconds: string): string {
  const at = new Date(Number(seconds) * 1000);
  if (Number.isNaN(at.getTime())) return "";
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${String(at.getFullYear())}-${pad(at.getMonth() + 1)}-${pad(at.getDate())} ${pad(at.getHours())}:${pad(at.getMinutes())}`;
}

function Snapshots() {
  const t = useTranslations();
  const dialog = useForm("OPNsense", "Core", "snapshot");
  const grid = useFormGrid("OPNsense", "Core", "snapshot", "snapshot");
  const [reload, setReload] = useState(0);
  const states: Record<string, string> = {
    N: t("Snapshot is active right now"),
    R: t("Snapshot will be active after reboot"),
    NR: t("Snapshot is active and will be used on reboots"),
    "-": t("Snapshot is not active"),
  };
  const failed = [dialog, grid].find((found) => found instanceof Error);
  if (failed instanceof Error)
    return <Alert severity="error">{failed.message}</Alert>;
  if (!dialog || !grid || dialog instanceof Error || grid instanceof Error)
    return <LinearProgress />;
  const activate = async (row: Row) => {
    const answer = await call<{ result?: unknown }>(
      "POST",
      `/api/core/snapshots/activate/${shownValue(row, "uuid")}`,
      {},
    );
    if (answer.result) setReload((count) => count + 1);
  };
  return (
    <ModelGrid
      grid={grid}
      dialog={dialog}
      title={t("Edit snapshot")}
      select={false}
      reload={reload}
      formatters={{
        timestamp: (row) => localTime(shownValue(row, "created")),
        active: (row) => {
          const value = shownValue(row, "active") || "-";
          const description = states[value];
          return description ? (
            // The tooltip names its child with the (string) title: aria-label.
            <Tooltip title={description}>
              <span>{value} ⓘ</span>
            </Tooltip>
          ) : (
            value
          );
        },
      }}
      rowCommands={(row) => (
        <Tooltip title={t("Activate")}>
          <IconButton
            size="small"
            aria-label={t("Activate")}
            onClick={() => void activate(row)}
          >
            <CheckIcon fontSize="small" />
          </IconButton>
        </Tooltip>
      )}
      endpoints={{
        search: "/api/core/snapshots/search",
        get: "/api/core/snapshots/get/",
        set: "/api/core/snapshots/set/",
        add: "/api/core/snapshots/add/",
        del: "/api/core/snapshots/del/",
      }}
    />
  );
}

export function CoreSnapshots() {
  const t = useTranslations();
  const [supported, setSupported] = useState<boolean>();
  useEffect(() => {
    call<{ supported?: boolean }>(
      "GET",
      "/api/core/snapshots/is_supported/",
    ).then(
      (answer) => setSupported(answer.supported === true),
      () => setSupported(false),
    );
  }, []);
  if (supported === undefined) return <LinearProgress />;
  if (!supported)
    return (
      <Alert severity="warning">
        {t("Snapshots are only available when a ZFS file system is used.")}
        <br />
        {t(
          "For more information on how to migrate to ZFS, please refer to our documentation or support resources.",
        )}
      </Alert>
    );
  return <Snapshots />;
}
