// The star by the page's title (opnsense_favorites.js): the page made a favourite of the
// user's, or not, through `core/menu/set_favorite`; the star turns back when the save is
// refused. The URL is the selected menu entry's, with the current tab for a tabbed page.
import StarIcon from "@mui/icons-material/Star";
import StarBorderIcon from "@mui/icons-material/StarBorder";
import IconButton from "@mui/material/IconButton";
import Tooltip from "@mui/material/Tooltip";
import { useState } from "react";
import { call } from "../api";
import { useTranslations } from "../i18n";

export function FavoriteStar({
  url,
  favorites,
  onChange,
}: {
  url: string;
  favorites: string[];
  onChange: (favorites: string[]) => void;
}) {
  const t = useTranslations();
  const stored = favorites.includes(url);
  // Shown as asked while the save runs; the stored state again if it fails.
  const [asked, setAsked] = useState<boolean>();
  const shown = asked ?? stored;
  const toggle = async () => {
    const next = !shown;
    setAsked(next);
    try {
      const answer = await call<{ result?: string }>(
        "POST",
        "/api/core/menu/set_favorite/",
        { menuUrl: url, isFavorite: next ? "1" : "0" },
      );
      if (answer.result === "saved")
        onChange(
          next
            ? [...favorites.filter((found) => found !== url), url]
            : favorites.filter((found) => found !== url),
        );
    } catch {
      // the stock script reverts on an error too
    } finally {
      setAsked(undefined);
    }
  };
  const label = shown ? t("Remove Favorite") : t("Add Favorite");
  return (
    <Tooltip title={label}>
      <IconButton aria-label={label} onClick={() => void toggle()}>
        {shown ? <StarIcon /> : <StarBorderIcon />}
      </IconButton>
    </Tooltip>
  );
}
