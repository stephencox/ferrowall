// The frame every page sits in, as views/layouts/default.volt draws it: the header with the
// host, the menu search and the user, the menu, and the page with its title.
import MenuIcon from "@mui/icons-material/Menu";
import Alert from "@mui/material/Alert";
import AppBar from "@mui/material/AppBar";
import Box from "@mui/material/Box";
import Stack from "@mui/material/Stack";
import Drawer from "@mui/material/Drawer";
import IconButton from "@mui/material/IconButton";
import Skeleton from "@mui/material/Skeleton";
import Toolbar from "@mui/material/Toolbar";
import Typography from "@mui/material/Typography";
import { useTheme } from "@mui/material/styles";
import useMediaQuery from "@mui/material/useMediaQuery";
import { Suspense, useEffect, useState, type LazyExoticComponent } from "react";
import { call } from "../api";
import type { Boot } from "../boot";
import { useTranslations, useTranslationsReady } from "../i18n";
import { phpGuiUrl, useLocation } from "../navigation";
import { pageFor, pages as installed, type Page, type Pages } from "../pages";
import { Breadcrumbs } from "./Breadcrumbs";
import { FavoriteStar } from "./FavoriteStar";
import { GuardBanner } from "./GuardBanner";
import { Menu } from "./Menu";
import { favoriteUrl, selectedTrail } from "./menu";
import { MenuSearch } from "./MenuSearch";
import { PageBoundary } from "./PageBoundary";
import { PhpGuiPage } from "./PhpGuiPage";
import { Loading } from "./states";
import { StatusBanner, StatusDot, useSystemStatus } from "./SystemStatus";
import type { MenuEntry, ShellFacts } from "./types";
import { APPBAR_HEIGHT, SIDEBAR } from "../theme";

const DRAWER = 280;

/** `boot`: the shell's and the menu's requests, already started (main.tsx); without it the
 * shell makes them. */
export function Shell({
  pages = installed,
  boot,
}: {
  pages?: Pages;
  boot?: Boot;
}) {
  const t = useTranslations();
  const translated = useTranslationsReady();
  const location = useLocation();
  const [facts, setFacts] = useState<ShellFacts>();
  const [menu, setMenu] = useState<MenuEntry[]>();
  const [failed, setFailed] = useState<string>();
  const [favorites, setFavorites] = useState<string[]>([]);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const theme = useTheme();
  const wide = useMediaQuery(theme.breakpoints.up("md"), {
    defaultMatches: true,
    noSsr: true,
  });
  // Below `sm` the header keeps the menu button, the host, the search and the status: the
  // product mark and the user name have no room on a phone.
  const phone = !useMediaQuery(theme.breakpoints.up("sm"), {
    defaultMatches: true,
    noSsr: true,
  });
  const hiddenOnPhone = phone ? "none" : undefined;
  useEffect(() => {
    const fail = (error: unknown) => setFailed(String(error));
    (boot?.shell ?? call<ShellFacts>("GET", "/ferrowall/shell")).then(
      (found) => {
        setFacts(found);
        setFavorites(
          (found.favorites ?? []).filter(
            (url): url is string => typeof url === "string",
          ),
        );
      },
      fail,
    );
    // /ferrowall/menu is not escaped (shell.rs), so its texts are used as they come.
    (boot?.menu ?? call<MenuEntry[]>("GET", "/ferrowall/menu")).then(
      setMenu,
      fail,
    );
  }, [boot]);
  // A link followed closes the narrow screen's menu: a new page does, and 26.7.10's layout
  // closes it for another tab of the same page too.
  const href = `${location.path}#${location.tab}`;
  const [shownAt, setShownAt] = useState(href);
  if (shownAt !== href) {
    setShownAt(href);
    setDrawerOpen(false);
  }
  const trail = menu ? selectedTrail(menu, location) : [];
  const starred = favoriteUrl(trail, location);
  const page = pageFor(location.pathname, pages);
  // opnsense_status.js asks once per page load, with the page's path.
  const system = useSystemStatus(location.pathname);
  const here = location.tab
    ? `${location.path}#${location.tab}`
    : location.path;
  return (
    <Box sx={{ display: "flex" }}>
      <AppBar
        position="fixed"
        sx={{ zIndex: (theme) => theme.zIndex.drawer + 1 }}
      >
        <Toolbar sx={{ gap: phone ? 1 : 2, minHeight: APPBAR_HEIGHT }}>
          {!wide && (
            <IconButton
              color="inherit"
              edge="start"
              aria-label={t("Menu")}
              onClick={() => setDrawerOpen(true)}
            >
              <MenuIcon />
            </IconButton>
          )}
          {/* The product's own name, not a translated text. */}
          <Typography
            variant="caption"
            sx={{
              color: "text.secondary",
              fontWeight: 600,
              display: hiddenOnPhone,
            }}
          >
            ferrowall
          </Typography>
          <Typography
            variant="h6"
            component="div"
            // On a phone the host gives way to the search, cut short with an ellipsis.
            sx={{ flexGrow: 1, minWidth: phone ? 0 : undefined }}
            noWrap
          >
            {facts?.hostname}
          </Typography>
          {facts && <MenuSearch shell={facts} pages={pages} phone={phone} />}
          <Typography noWrap sx={{ display: hiddenOnPhone }}>
            {facts?.user}
          </Typography>
          <StatusDot
            status={system.status}
            refused={system.refused}
            onDismissed={system.reload}
          />
        </Toolbar>
      </AppBar>
      <Drawer
        variant={wide ? "permanent" : "temporary"}
        open={wide || drawerOpen}
        onClose={() => setDrawerOpen(false)}
        sx={{
          width: DRAWER,
          flexShrink: 0,
          "& .MuiDrawer-paper": {
            width: DRAWER,
            boxSizing: "border-box",
            backgroundColor: SIDEBAR.background,
            color: SIDEBAR.text,
            border: 0,
          },
        }}
      >
        <Toolbar sx={{ minHeight: APPBAR_HEIGHT }} />
        {menu && facts && (
          <Menu
            entries={menu}
            trail={trail}
            shell={facts}
            pages={pages}
            favorites={favorites}
          />
        )}
      </Drawer>
      <Box
        component="main"
        data-path={location.path}
        sx={{
          flexGrow: 1,
          p: { xs: 2, md: 3 },
          minWidth: 0,
          backgroundColor: "background.default",
        }}
      >
        <Toolbar sx={{ minHeight: APPBAR_HEIGHT }} />
        {failed && <Alert severity="error">{failed}</Alert>}
        <Stack
          direction="row"
          data-breadcrumbs=""
          sx={{ alignItems: "flex-start" }}
        >
          {menu ? (
            <Breadcrumbs trail={trail} hostname={facts?.hostname} />
          ) : (
            !failed && (
              // The title's own height, so the page below doesn't move when it comes.
              <Typography
                variant="h5"
                component="div"
                aria-hidden
                sx={{ mb: 2, width: "40%" }}
              >
                <Skeleton />
              </Typography>
            )
          )}
          {starred && facts && (
            <FavoriteStar
              url={starred}
              favorites={favorites}
              onChange={setFavorites}
            />
          )}
        </Stack>
        <StatusBanner status={system.status} />
        {facts && <GuardBanner facts={facts} path={here} />}
        <PageBoundary key={location.path}>
          {/* A page waits only for the catalog, so it draws in the user's language from
              the start; the PHP GUI's link needs the facts' port too. */}
          {page ? (
            translated ? (
              <PageView page={page} tab={location.tab} />
            ) : (
              <Loading />
            )
          ) : translated && facts ? (
            <PhpGuiPage url={phpGuiUrl(here, facts)} />
          ) : (
            !failed && <Loading />
          )}
        </PageBoundary>
      </Box>
    </Box>
  );
}

function PageView({
  page: View,
  tab,
}: {
  page: LazyExoticComponent<Page>;
  tab: string;
}) {
  return (
    <Suspense fallback={<Loading />}>
      <View tab={tab} />
    </Suspense>
  );
}
