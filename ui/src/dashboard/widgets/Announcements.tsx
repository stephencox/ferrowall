// www/js/widgets/Announcements.js: the product feed's items (title, date linked to the
// item, description), asked hourly; an empty feed says it couldn't be reached. Stock reads
// the description's entities and inserts the result as HTML, so the feed's markup renders;
// here it is shown as its text, nothing from the feed drawn as elements.
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import Typography from "@mui/material/Typography";
import { decodeEntities } from "../../html";
import { TableWidget } from "../TableWidget";
import { useWidgetData, type WidgetProps, type WidgetType } from "../Widget";
import { keyer } from "../../unique";

interface Item {
  title?: unknown;
  description?: unknown;
  link?: unknown;
  pubDate?: unknown;
}

function text(value: unknown): string {
  return typeof value === "string" || typeof value === "number"
    ? decodeEntities(String(value))
    : "";
}

/** Markup's text: parsed inertly (no scripts run, nothing loads) and read back. */
function stripped(html: string): string {
  const parsed = new DOMParser().parseFromString(html, "text/html");
  return parsed.body.textContent ?? "";
}

/** A link the feed gives, when it is a web address (never `javascript:` and the like). */
function web(link: string): string | undefined {
  return /^https?:\/\//i.test(link) ? link : undefined;
}

function AnnouncementsWidget({ translations, tick }: WidgetProps) {
  const data = useWidgetData<{ items?: Item[] }>(
    "/api/core/dashboard/product_info_feed",
    tick,
  );
  if (!data) return null;
  const items = Array.isArray(data.items) ? data.items : [];
  if (items.length === 0) return <Box>{translations.no_feed}</Box>;
  const key = keyer();
  return (
    <TableWidget
      headerless
      rows={items.map((item) => ({
        key: key(`${text(item.link)} ${text(item.title)}`),
        cells: {
          item: (
            <div>
              <Typography
                component="strong"
                color="primary"
                sx={{ fontWeight: 700, display: "block" }}
              >
                {text(item.title)}
              </Typography>
              <Typography variant="caption" component="div">
                <em>
                  <Link
                    href={web(text(item.link))}
                    target="_new"
                    rel="noopener noreferrer"
                    color="text.secondary"
                  >
                    {text(item.pubDate)}
                  </Link>
                </em>
              </Typography>
              <div>{stripped(text(item.description))}</div>
            </div>
          ),
        },
      }))}
    />
  );
}

export const Announcements: WidgetType = {
  component: AnnouncementsWidget,
  tickTimeout: 3600,
  maxHeight: 350,
};
