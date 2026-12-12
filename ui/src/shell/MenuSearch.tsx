// The menu search in the header: every entry the user may open, by its place in the menu
// (/api/core/menu/search, as the stock header's search box reads it).
import Autocomplete from "@mui/material/Autocomplete";
import TextField from "@mui/material/TextField";
import { useState } from "react";
import { browser, call } from "../api";
import { decodeEntities } from "../html";
import { useTranslations } from "../i18n";
import { destination, navigate } from "../navigation";
import type { Pages } from "../pages";
import type { MenuSearchItem, ShellFacts } from "./types";

export function MenuSearch({
  shell,
  pages,
  phone = false,
}: {
  shell: ShellFacts;
  pages: Pages;
  /** Below `sm`: the search takes the header's room left over, never so little that its
   * arrow covers the "Search" label. */
  phone?: boolean;
}) {
  const t = useTranslations();
  const [items, setItems] = useState<MenuSearchItem[] | null>(null);
  const load = () => {
    if (items !== null) return;
    call<MenuSearchItem[]>("GET", "/api/core/menu/search?q=").then(
      (found) =>
        setItems(
          found
            .filter((item) => item.Url !== "")
            .map((item) => ({
              ...item,
              Url: decodeEntities(item.Url),
              breadcrumb: decodeEntities(item.breadcrumb),
            })),
        ),
      () => setItems([]),
    );
  };
  return (
    <Autocomplete
      size="small"
      sx={
        phone
          ? { flexGrow: 1, flexBasis: 0, minWidth: 120 }
          : { width: { xs: 160, sm: 320 } }
      }
      options={items ?? []}
      loading={items === null}
      onOpen={load}
      getOptionLabel={(item) => item.breadcrumb}
      getOptionKey={(item) => `${item.breadcrumb} ${item.Url}`}
      onChange={(_, item) => {
        if (!item) return;
        const target = destination(item.Url, shell, pages);
        if (target.kind === "page") navigate(target.path, target.tab);
        else if (target.kind === "server") browser.assign(target.url);
        // A PHP GUI page or another site opens in a new tab, as the menu opens it.
        else browser.open(target.url);
      }}
      renderInput={(params) => <TextField {...params} label={t("Search")} />}
    />
  );
}
