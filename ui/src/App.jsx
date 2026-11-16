import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { LogOut, Menu as MenuIcon, Monitor, Moon, PanelLeft, Search, SlidersHorizontal, Sun, User } from "lucide-react";
import { Login } from "./components/Login.jsx";
import { Page } from "./components/Page.jsx";
import { Palette } from "./components/Palette.jsx";
import { Sidebar } from "./components/Sidebar.jsx";
import { StatusBanner, StatusDot, useSystemStatus } from "./components/SystemStatus.jsx";
import { Boundary, Toasts } from "./components/ui.jsx";
import { getJson, onSession, postJson, session } from "./lib/api.js";
import { useRoute } from "./lib/router.js";

function stored(key, fallback) {
  try {
    return localStorage.getItem(key) ?? fallback;
  } catch {
    return fallback;
  }
}
function store(key, value) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Preference only; fine to lose.
  }
}

const themes = ["system", "light", "dark"];
const themeIcon = { system: Monitor, light: Sun, dark: Moon };

export function App() {
  const user = useSyncExternalStore(onSession, session.user);
  // PHP's session cookie covers every tab: a tab opened after signing in takes over the
  // browser's session (HttpOnly cookie) before deciding to show the login screen.
  const [adopting, setAdopting] = useState(() => !session.user());
  useEffect(() => {
    if (!adopting) return undefined;
    let live = true;
    getJson("/api/core/auth/session")
      .then((data) => {
        if (live && data?.status === "ok" && data.token) session.set(data.token, data.username);
      })
      .catch(() => {})
      .finally(() => live && setAdopting(false));
    return () => {
      live = false;
    };
  }, [adopting]);
  if (!user && adopting) return null;
  return <Toasts>{user ? <Shell user={user} /> : <Login />}</Toasts>;
}

function Shell({ user }) {
  const { route, navigate, pending } = useRoute();
  const [palette, setPalette] = useState(false);
  const [focus, setFocus] = useState(null);
  const [hostname, setHostname] = useState("");
  const [theme, setTheme] = useState(() => stored("opnsense-theme", "system"));
  const [collapsed, setCollapsed] = useState(() => stored("opnsense-rail", "0") === "1");
  const [drawer, setDrawer] = useState(false);
  const [portedOnly, setPortedOnly] = useState(() => stored("opnsense-ported-only", "0") === "1");
  const system = useSystemStatus(route);

  useEffect(() => {
    if (theme === "system") delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = theme;
    store("opnsense-theme", theme);
  }, [theme]);
  useEffect(() => store("opnsense-rail", collapsed ? "1" : "0"), [collapsed]);
  useEffect(() => store("opnsense-ported-only", portedOnly ? "1" : "0"), [portedOnly]);

  useEffect(() => {
    getJson("/api/core/system/general")
      .then((body) => {
        const general = body?.general;
        if (general?.hostname) setHostname(general.domain ? `${general.hostname}.${general.domain}` : general.hostname);
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    const onKey = (event) => {
      const typing = /INPUT|TEXTAREA|SELECT/.test(document.activeElement?.tagName ?? "");
      if ((event.key === "k" && (event.metaKey || event.ctrlKey)) || (event.key === "/" && !typing)) {
        event.preventDefault();
        setPalette(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // Drop the highlight once the flash has played, so it does not stick.
  useEffect(() => {
    if (!focus) return undefined;
    const timer = setTimeout(() => setFocus(null), 2600);
    return () => clearTimeout(timer);
  }, [focus]);

  useEffect(() => {
    document.title = hostname ? `${hostname} | OPNsense` : "OPNsense";
  }, [hostname]);

  // The stock GUI's sign-out link is /index.php?logout.
  useEffect(() => {
    if (route === "/index.php?logout") logout();
  }, [route]);

  async function logout() {
    const token = session.token();
    try {
      await postJson("/api/core/auth/logout", { token });
    } finally {
      session.clear();
      window.location.hash = "";
    }
  }

  const nextTheme = themes[(themes.indexOf(theme) + 1) % themes.length];
  const ThemeIcon = themeIcon[theme];
  const actions = useMemo(
    () => [
      { label: `Switch to ${nextTheme} theme`, icon: <Moon size={16} />, run: () => setTheme(nextTheme) },
      { label: portedOnly ? "Show every OPNsense page in the menu" : "Show only ported pages in the menu", icon: <SlidersHorizontal size={16} />, run: () => setPortedOnly(!portedOnly) },
      { label: "Sign out", icon: <LogOut size={16} />, run: logout },
    ],
    [nextTheme, portedOnly],
  );

  return (
    <div className={["shell", collapsed ? "railed" : "", drawer ? "drawer-open" : ""].join(" ")}>
      <a className="skip" href="#main">
        Skip to content
      </a>
      <Boundary>
      <Sidebar
          route={route}
          collapsed={collapsed}
          portedOnly={portedOnly}
          setPortedOnly={setPortedOnly}
          onLogout={logout}
          onNavigate={() => setDrawer(false)}
        />
      </Boundary>
      {drawer ? <div className="scrim" onClick={() => setDrawer(false)} /> : null}
      <div className="main-col">
        <header className="topbar">
          <button type="button" className="icon only-mobile" aria-label="Open menu" onClick={() => setDrawer(true)}>
            <MenuIcon size={18} />
          </button>
          <button type="button" className="icon only-desktop" aria-label={collapsed ? "Expand menu" : "Collapse menu"} onClick={() => setCollapsed(!collapsed)}>
            <PanelLeft size={18} />
          </button>
          <button type="button" className="search-trigger" data-region="search" onClick={() => setPalette(true)}>
            <Search size={15} />
            <span>Search pages and settings</span>
            <kbd>{/Mac/.test(navigator.platform) ? "⌘K" : "Ctrl K"}</kbd>
          </button>
          <div className="grow" />
          <StatusDot status={system.status} refresh={system.refresh} />
          {hostname ? <span className="host mono" data-region="hostname" title="This firewall">{hostname}</span> : null}
          <button type="button" className="icon" aria-label={`Theme: ${theme}. Switch to ${nextTheme}.`} title={`Theme: ${theme}`} onClick={() => setTheme(nextTheme)}>
            <ThemeIcon size={17} />
          </button>
          <span className="who" data-region="user">
            <User size={15} /> {user}
          </span>
          <button type="button" className="icon" aria-label="Sign out" title="Sign out" onClick={logout}>
            <LogOut size={17} />
          </button>
          <span className={pending ? "progress on" : "progress"} aria-hidden="true" />
        </header>
        <main id="main" data-region="content" className={pending ? "content pending" : "content"}>
          <StatusBanner status={system.status} />
          <Boundary key={route}>
            <Page key={route} route={route} focus={focus} navigate={navigate} />
          </Boundary>
        </main>
      </div>
      {palette ? (
        <Palette
          actions={actions}
          onClose={() => setPalette(false)}
          onPage={(url) => navigate(url)}
          onSetting={(item) => {
            navigate(item.url);
            setFocus(item.field);
          }}
        />
      ) : null}
    </div>
  );
}
