// The service widget in the page's header (opnsense_ui.js updateServiceControlUI()): the
// state from `/api/<service>/service/status`, restart and stop while it runs, start while
// it is stopped, nothing when it is disabled or unknown; each action, then the state again.
import PlayArrowIcon from "@mui/icons-material/PlayArrow";
import ReplayIcon from "@mui/icons-material/Replay";
import StopIcon from "@mui/icons-material/Stop";
import Chip from "@mui/material/Chip";
import CircularProgress from "@mui/material/CircularProgress";
import IconButton from "@mui/material/IconButton";
import Stack from "@mui/material/Stack";
import Tooltip from "@mui/material/Tooltip";
import { useEffect, useState, type ReactNode } from "react";
import { call } from "../api";
import { useRequest } from "../request";

interface Status {
  status?: string;
  widget?: Partial<Record<`caption_${Command}`, string>>;
}

type Command = "start" | "restart" | "stop";

const ICONS: Record<Command, ReactNode> = {
  start: <PlayArrowIcon fontSize="small" />,
  restart: <ReplayIcon fontSize="small" />,
  stop: <StopIcon fontSize="small" />,
};

interface Props {
  service: string;
  /** Changed after the page's own Apply, which signals the widget as the stock one does. */
  refresh?: number;
}

export function ServiceControl({ service, refresh = 0 }: Props) {
  const [status, setStatus] = useState<Status>();
  const [busy, setBusy] = useState(false);
  // The state is read again after the page's Apply (`refresh`) and after each action.
  const [request, again] = useRequest({ service, refresh });
  useEffect(() => {
    call<Status>("POST", `/api/${request.service}/service/status`, {}).then(
      setStatus,
      () => setStatus(undefined),
    );
  }, [request]);

  const run = async (command: Command) => {
    setBusy(true);
    try {
      await call<unknown>("POST", `/api/${service}/service/${command}`, {});
    } catch {
      // The stock widget shows the state again whatever the action answered.
    } finally {
      setBusy(false);
      again();
    }
  };

  const running = status?.status === "running";
  const stopped = status?.status === "stopped";
  if (!running && !stopped) return null;
  const commands: Command[] = running ? ["restart", "stop"] : ["start"];
  return (
    <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
      <Chip
        size="small"
        color={running ? "success" : "error"}
        aria-label={status?.status}
        label={running ? ICONS.start : ICONS.stop}
      />
      {busy ? (
        <CircularProgress size={20} />
      ) : (
        commands.map((command) => {
          const caption = status?.widget?.[`caption_${command}`] ?? command;
          return (
            <Tooltip key={command} title={caption}>
              <IconButton
                size="small"
                aria-label={caption}
                onClick={() => void run(command)}
              >
                {ICONS[command]}
              </IconButton>
            </Tooltip>
          );
        })
      )}
    </Stack>
  );
}
