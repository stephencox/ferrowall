// www/js/widgets/Picture.js: the box's picture (System › Settings › General), asked once and
// drawn without the frame's title; none, or one that won't draw, links to the settings.
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import { useState } from "react";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";

interface Answer {
  result: string;
  mime?: string;
  picture?: string;
}

function PictureWidget({ translations }: WidgetProps) {
  const found = useWidgetData<Answer>("/api/core/dashboard/picture", 0);
  const [broken, setBroken] = useState(false);
  if (!found) return null;
  if (found.result !== "ok" || broken)
    return (
      <Box sx={{ p: 0.5 }}>
        <Link href="/system_general.php">{translations.nopicture}</Link>
      </Box>
    );
  return (
    <Box sx={{ p: 0.5, textAlign: "center" }}>
      <img
        src={`data:${found.mime ?? ""};base64,${found.picture ?? ""}`}
        alt={translations.title ?? ""}
        style={{ maxWidth: "100%", height: "auto" }}
        onError={() => setBroken(true)}
      />
    </Box>
  );
}

export const Picture: WidgetType = {
  component: PictureWidget,
  titleVisible: false,
};
