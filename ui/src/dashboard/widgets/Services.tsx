// www/js/widgets/Services.js: the services by description, each with its controls (a
// running one Stop and Restart, a stopped one Start, a locked one Restart only) coloured by
// its state, every tick. A control clicked spins until its action answers; meanwhile the
// list isn't asked again and the other controls do nothing, then the list is asked anew.
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import RefreshIcon from "@mui/icons-material/Refresh";
import StopIcon from "@mui/icons-material/Stop";
import Box from "@mui/material/Box";
import CircularProgress from "@mui/material/CircularProgress";
import IconButton from "@mui/material/IconButton";
import Link from "@mui/material/Link";
import { useState, type ReactNode } from "react";
import { call } from "../../api";
import { decodeEntities } from "../../html";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";

interface Service {
  id: string;
  description: string;
  locked: unknown;
  running: unknown;
}

type Action = "start" | "stop" | "restart";

const ICONS: Record<Action, ReactNode> = {
  start: <PlayArrowIcon fontSize="inherit" />,
  stop: <StopIcon fontSize="inherit" />,
  restart: <RefreshIcon fontSize="inherit" />,
};

function ServicesWidget({ translations, tick }: WidgetProps) {
  // The list is asked on each tick and after each action (`done`), but not while an
  // action runs: its key then stays as it was. Both only grow, so a new key never repeats.
  const [busy, setBusy] = useState<{ control: string; key: number }>();
  const [done, setDone] = useState(0);
  const key = busy === undefined ? tick + done : busy.key;
  const data = useWidgetData<{ rows?: Service[] }>(
    "/api/core/service/search",
    key,
  );
  if (!data) return null;
  const rows = Array.isArray(data.rows) ? [...data.rows] : [];
  if (rows.length === 0)
    return (
      <Box sx={{ textAlign: "center", p: 1 }}>
        <Link href="/ui/core/service">{translations.noservices}</Link>
      </Box>
    );
  rows.sort((a, b) =>
    String(a.description).localeCompare(String(b.description)),
  );

  const act = async (action: Action, service: Service) => {
    if (busy !== undefined) return;
    setBusy({ control: `${action}/${service.id}`, key });
    try {
      await call("POST", `/api/core/service/${action}/${service.id}`, {});
    } catch {
      // Stock refreshes the list whatever the action answered.
    }
    setBusy(undefined);
    setDone((count) => count + 1);
  };

  return (
    <Box
      role="table"
      sx={{
        display: "grid",
        gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))",
      }}
    >
      {rows.map((service) => {
        const running = Boolean(Number(service.running));
        const locked = Boolean(Number(service.locked));
        const actions: Action[] = locked
          ? ["restart"]
          : running
            ? ["stop", "restart"]
            : ["start"];
        const description = decodeEntities(String(service.description));
        const state = running ? translations.running : translations.stopped;
        return (
          <Box
            role="row"
            key={service.id}
            title={`${description} (${state ?? ""})`}
            sx={{ display: "flex", alignItems: "center", px: 1, minWidth: 0 }}
          >
            {actions.length === 1 && <Box sx={{ width: 28, flexShrink: 0 }} />}
            {actions.map((action) => {
              const spinning = busy?.control === `${action}/${service.id}`;
              return (
                <IconButton
                  key={action}
                  size="small"
                  color={running ? "success" : "error"}
                  aria-label={`${translations[action] ?? action}: ${description}`}
                  title={translations[action]}
                  onClick={() => void act(action, service)}
                >
                  {spinning ? (
                    <CircularProgress size={14} color="inherit" />
                  ) : (
                    ICONS[action]
                  )}
                </IconButton>
              );
            })}
            <Box
              role="cell"
              sx={{
                p: 0.5,
                whiteSpace: "nowrap",
                fontWeight: 500,
                overflow: "hidden",
                textOverflow: "ellipsis",
                width: "100%",
              }}
            >
              {description}
            </Box>
          </Box>
        );
      })}
    </Box>
  );
}

export const Services: WidgetType = {
  component: ServicesWidget,
  maxHeight: 650,
};
