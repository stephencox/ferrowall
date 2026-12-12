// The page's title: the selected menu path, as the stock pages head themselves
// ("System: Settings: Cron"), and the browser tab's title as the stock layout writes it.
import Typography from "@mui/material/Typography";
import { useEffect } from "react";
import type { MenuEntry } from "./types";

export function Breadcrumbs({
  trail,
  hostname,
}: {
  trail: MenuEntry[];
  /** Left out of the browser tab's title until the shell's facts are in. */
  hostname?: string;
}) {
  const names = trail.map((entry) => entry.VisibleName);
  const title = [...names]
    .reverse()
    .concat(hostname ?? [])
    .join(" | ");
  useEffect(() => {
    document.title = title;
  }, [title]);
  if (names.length === 0) return null;
  return (
    <Typography variant="h5" component="h1" sx={{ mb: 2, fontWeight: 600 }}>
      {names.join(": ")}
    </Typography>
  );
}
