// views/OPNsense/Diagnostics/systemactivity.volt: `top`'s threads from
// `diagnostics/activity/get_activity`, paged, sorted (memory sizes as sizes) and searched
// here, with top's summary lines on asking, and Refresh fetching them again.
import InfoOutlinedIcon from "@mui/icons-material/InfoOutlined";
import RefreshIcon from "@mui/icons-material/Refresh";
import Button from "@mui/material/Button";
import IconButton from "@mui/material/IconButton";
import Stack from "@mui/material/Stack";
import Typography from "@mui/material/Typography";
import { useCallback, useEffect, useState } from "react";
import { call } from "../../api";
import type { FormGrid } from "../../forms/types";
import { localSearch, memsize } from "../../grid/local";
import { ModelGrid } from "../../grid/ModelGrid";
import type { Row, SearchRequest } from "../../grid/search";
import { useTranslations } from "../../i18n";
import { useRequest } from "../../request";

interface Activity {
  headers?: string[];
  details?: Row[];
}

const COLUMNS = [
  "PID",
  "USERNAME",
  "PRI",
  "NICE",
  "SIZE",
  "RES",
  "STATE",
  "C",
  "TIME",
  "WCPU",
  "COMMAND",
];

function topGrid(t: (text: string) => string): FormGrid {
  const column = (id: string, visible = true) => ({
    "column-id": id,
    label: t(id),
    type: "string",
    visible: visible ? "true" : "false",
    sortable: "true",
    identifier: "false",
  });
  return {
    edit_dialog_id: "",
    table_id: "grid-top",
    fields: [
      { ...column("THR", false), identifier: "true" },
      ...COLUMNS.map((id) => column(id)),
    ],
  };
}

export function DiagnosticsActivity() {
  const t = useTranslations();
  const [activity, setActivity] = useState<Activity>();
  const [summary, setSummary] = useState(false);
  // The activity, read again on Refresh.
  const [request, fetchAgain] = useRequest({
    path: "/api/diagnostics/activity/get_activity",
  });
  useEffect(() => {
    call<Activity>("GET", request.path).then(setActivity, () =>
      setActivity({}),
    );
  }, [request]);
  const source = useCallback(
    (request: SearchRequest) =>
      Promise.resolve(
        localSearch(activity?.details ?? [], request, {
          SIZE: memsize,
          RES: memsize,
        }),
      ),
    [activity],
  );
  return (
    <Stack spacing={2}>
      <ModelGrid
        grid={topGrid(t)}
        select={false}
        source={source}
        endpoints={{ search: "", get: "" }}
      />
      <Stack direction="row" sx={{ justifyContent: "space-between" }}>
        <Typography variant="caption" component="div">
          {summary &&
            (activity?.headers ?? []).map((line) => (
              <div key={line}>{line}</div>
            ))}
        </Typography>
        <Stack direction="row" spacing={1}>
          {activity?.headers && !summary && (
            <IconButton
              aria-label={t("Show the summary")}
              onClick={() => setSummary(true)}
            >
              <InfoOutlinedIcon />
            </IconButton>
          )}
          <Button
            variant="outlined"
            endIcon={<RefreshIcon />}
            onClick={() => {
              // The summary is hidden until asked for again.
              setSummary(false);
              fetchAgain();
            }}
          >
            {t("Refresh")}
          </Button>
        </Stack>
      </Stack>
    </Stack>
  );
}
