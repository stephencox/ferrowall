import { Suspense, useCallback, useMemo, useState } from "react";
import { CircleHelp, Construction, ExternalLink, SlidersHorizontal } from "lucide-react";
import { Dashboard } from "./Dashboard.jsx";
import { Grid } from "./Grid.jsx";
import { ReadPanel } from "./ReadPanel.jsx";
import { SettingsForm } from "./SettingsForm.jsx";
import { Boundary, Skeleton, Switch } from "./ui.jsx";
import { Try } from "./Try.jsx";
import { FirewallStats, HealthReport, TrafficReport } from "./Reports.jsx";
import { ApiKeys, ApplyButton, CrlForm, DhcpForm, Password, PeerBuilder, Power, Probe, Vouchers } from "../Status.jsx";
import { featureById, menu, pageByUrl, pageList, portedCount, tabsFor } from "../lib/meta.js";
import { pages } from "../pages.js";
import { areaParts } from "../areas/index.js";
import { resolvePage, toMenuUrl, toRoute } from "../lib/router.js";
import { ViewContext } from "../lib/view.js";
import { PageLoad, nextPageLoad } from "../lib/api.js";

const cron = {
  search: "/api/cron/settings/search_jobs",
  add: "/api/cron/settings/add_job",
  del: "/api/cron/settings/del_job",
  recordKey: "job",
  noun: "job",
  apply: "/api/cron/service/reconfigure",
  columns: ["minutes", "hours", "days", "months", "weekdays", "description", "command"],
};

function resolve(feature, part) {
  if (typeof part === "object") return [part];
  const [kind, arg] = [part.split(":")[0], part.slice(part.indexOf(":") + 1)];
  const has = part.includes(":");
  switch (kind) {
    case "form":
      return feature.form ? [{ type: "form", form: feature.form }] : [];
    case "forms":
      return (feature.forms ?? []).filter((form) => form.title === arg).map((form) => ({ type: "form", form }));
    case "records":
      return feature.records ? [{ type: "grid", spec: feature.records }] : [];
    case "more":
      return (feature.more ?? []).filter((grid) => grid.noun === arg).map((spec) => ({ type: "grid", spec }));
    case "reads":
      return (feature.reads ?? []).filter((read) => !has || read.url.endsWith(arg) || read.url.includes(arg)).map((read) => ({ type: "read", read }));
    case "probes":
      return [{ type: "probes", probes: (feature.probes ?? []).filter((probe) => probe.label === arg) }];
    default:
      return [{ type: kind }];
  }
}

function Part({ part, feature }) {
  switch (part.type) {
    case "form":
      return <SettingsForm form={part.form} />;
    case "grid":
      return <Grid spec={part.spec} />;
    case "read":
      return <ReadPanel read={part.read} />;
    case "dashboard":
      return <Dashboard />;
    case "cron":
      return <Grid spec={cron} />;
    case "portstatus":
      return <PortStatus />;
    case "traffic":
      return <TrafficReport />;
    case "health":
      return <HealthReport />;
    case "fwstats":
      return <FirewallStats />;
    case "samples":
      return <Legacy title="Try a field"><Try samples={feature.samples} /></Legacy>;
    case "probes":
      return <Legacy title={part.probes[0]?.label}><Probe probes={part.probes} /></Legacy>;
    case "keys":
      return <Legacy title="API keys"><ApiKeys keys={feature.keys} /></Legacy>;
    case "crl":
      return <Legacy title="Revocation lists"><CrlForm crl={feature.crl} /></Legacy>;
    case "vouchers":
      return <Legacy title="Vouchers"><Vouchers voucher={feature.vouchers} /></Legacy>;
    case "builder":
      return <Legacy title="Peer generator"><PeerBuilder builder={feature.builder} /></Legacy>;
    case "dhcp":
      return <Legacy title="DHCP client"><DhcpForm dhcp={feature.dhcp} /></Legacy>;
    case "apply":
      return <Legacy title="Reset states"><ApplyButton url={feature.apply} /></Legacy>;
    case "password":
      return <Legacy title="Change password"><Password /></Legacy>;
    case "power":
      return <Legacy title="Power"><Power /></Legacy>;
    default: {
      const Custom = areaParts[part.type];
      return Custom ? <Custom {...part} feature={feature} /> : null;
    }
  }
}

function Legacy({ title, children }) {
  return (
    <section className="panel legacy">
      {title ? (
        <header className="panel-head">
          <h2>{title}</h2>
        </header>
      ) : null}
      {children}
    </section>
  );
}

export function Page({ route, focus, navigate }) {
  // A route is answered only by a page spec; a menu entry without one (e.g. the 26.7
  // menu's /system_advanced_firewall.php) resolves through aliases and tab fallbacks.
  const opened = toMenuUrl(route);
  const known = (candidate) => Boolean(pages[candidate]);
  const url = resolvePage(opened, known, [...pageList.map((item) => item.url), ...Object.keys(pages)]);
  const spec = pages[url];
  // A new page is a new load: its data is read afresh (a tab of the same page is not).
  const load = useMemo(() => nextPageLoad(), [url]);
  // A page the menu lists only at runtime (or never) can name its breadcrumb in its spec.
  // A fragment the menu does not list (e.g. firewall_rule_lookup.php's "#search=<rid>")
  // still names the page it is on.
  const page = pageByUrl.get(opened) ?? pageByUrl.get(opened.split("?")[0]) ?? pageByUrl.get(url) ?? pageByUrl.get(opened.split(/[?#]/)[0]) ?? (spec?.trail ? { url, title: spec.trail.at(-1), trail: spec.trail } : { url, title: "Page not found", trail: ["Page not found"] });
  const feature = spec?.feature ? featureById.get(spec.feature) : null;
  const parts = spec ? spec.parts.flatMap((part) => (feature || typeof part === "object" ? resolve(feature ?? {}, part) : [{ type: part }])) : [];
  const tabs = tabsFor(url);

  const [advanced, setAdvanced] = useState(false);
  const [fullHelp, setFullHelp] = useState(false);
  const [advancedCounts, setAdvancedCounts] = useState({});
  const setAdvancedCount = useCallback((key, value) => setAdvancedCounts((current) => (current[key] === value ? current : { ...current, [key]: value })), []);
  const hasAdvanced = Object.values(advancedCounts).some(Boolean) || parts.some((part) => part.type === "grid");
  const hasForms = parts.some((part) => part.type === "form");
  const view = useMemo(() => ({ advanced, fullHelp, focus, setAdvancedCount }), [advanced, fullHelp, focus, setAdvancedCount]);
  const crumbs = page.trail.length > 1 ? page.trail : [page.title];

  return (
    <PageLoad.Provider value={load}>
    <ViewContext.Provider value={view}>
      <header className="pagehead">
        <div>
          <p className="crumbs">{crumbs.slice(0, -1).join(": ")}</p>
          <h1>{tabs.length ? crumbs.at(-2) : crumbs.at(-1)}</h1>
        </div>
        <div className="grow" />
        {hasForms || hasAdvanced ? (
          <div className="view-switches">
            {hasAdvanced ? (
              <label className="inline-switch">
                <Switch checked={advanced} onChange={setAdvanced} label="Advanced mode" />
                <SlidersHorizontal size={14} /> Advanced mode
              </label>
            ) : null}
            {hasForms ? (
              <label className="inline-switch">
                <Switch checked={fullHelp} onChange={setFullHelp} label="Full help" />
                <CircleHelp size={14} /> Full help
              </label>
            ) : null}
          </div>
        ) : null}
      </header>
      {!tabs.length && spec?.soloTab ? (
        // A volt with a single tab (Cron "Jobs", Trust CA "Certificates").
        <nav className="tabs" aria-label="Page sections">
          <a href={`#${toRoute(url)}`} aria-current="page">{spec.soloTab}</a>
        </nav>
      ) : null}
      {tabs.length ? (
        <nav className="tabs" aria-label="Page sections">
          {tabs.map((tab) => (
            <a key={tab.url} href={`#${toRoute(tab.url)}`} aria-current={tab.url === url ? "page" : undefined} className={tab.ported ? "" : "unported"}>
              {tab.title}
            </a>
          ))}
        </nav>
      ) : null}
      <div className="page">
        {spec ? (
          parts.map((part, index) => (
            <Boundary key={`${url}-${index}`}>
              <Suspense fallback={<section className="panel"><Skeleton rows={6} /></section>}>
                <Part part={part} feature={feature} />
              </Suspense>
            </Boundary>
          ))
        ) : (
          pageByUrl.has(url) ? <NotPorted page={page} navigate={navigate} /> : <PageNotFound />
        )}
      </div>
    </ViewContext.Provider>
    </PageLoad.Provider>
  );
}

/** What the stock GUI answers for a URL that is no page (HTTP 404). */
function PageNotFound() {
  return (
    <section className="panel page-not-found">
      <header className="panel-head"><h2>Page not found</h2></header>
      <p>
        <a href="#" onClick={(event) => { event.preventDefault(); window.history.back(); }}>Go back to previous page</a>
      </p>
    </section>
  );
}

function NotPorted({ page, navigate }) {
  return (
    <section className="panel notported">
      <Construction size={28} />
      <div>
        <h2>{page.trail.join(": ")} is not ported yet</h2>
        <p>
          Stock OPNsense serves this screen from <code>{page.url}</code>. The Rust API does not answer it in this build, so there is nothing to show
          or save here.
        </p>
        <p>
          <button type="button" className="btn" onClick={() => navigate("/port/status")}>
            See what is ported
          </button>
        </p>
      </div>
    </section>
  );
}

function PortStatus() {
  const total = pageList.filter((page) => !page.external && !page.url.startsWith("/port/") && !page.logout);
  const done = total.filter((page) => page.ported);
  const sections = menu.filter((node) => node.key !== "Port" && node.key !== "Help");
  return (
    <>
      <section className="panel coverage">
        <div className="coverage-head">
          <strong>
            {done.length} <span>of {total.length}</span>
          </strong>
          <p>OPNsense menu pages answered by the Rust API. The rest open a placeholder that names the page they stand in for.</p>
        </div>
        <div className="bar big" role="meter" aria-valuenow={done.length} aria-valuemin={0} aria-valuemax={total.length} aria-label="Pages ported">
          <span style={{ width: `${(done.length / total.length) * 100}%` }} />
        </div>
      </section>
      {sections.map((section) => {
        const leaves = pageList.filter((page) => page.trail[0] === section.name && !page.external && !page.logout);
        if (!leaves.length) return null;
        const ported = leaves.filter((page) => page.ported).length;
        return (
          <section key={section.key} className="panel">
            <header className="panel-head">
              <h2>{section.name}</h2>
              <span className="tag quiet">
                {ported} of {leaves.length}
              </span>
            </header>
            <ul className="coverage-list">
              {leaves.map((page) => (
                <li key={page.url} className={page.ported ? "yes" : "no"}>
                  <a href={`#${toRoute(page.url)}`}>{page.trail.slice(1).join(": ")}</a>
                  <code>{page.url}</code>
                </li>
              ))}
            </ul>
          </section>
        );
      })}
      <p className="faint small">
        <ExternalLink size={12} /> {portedCount()} menu entries map to a feature in <code>ui/src/pages.js</code>.
      </p>
    </>
  );
}
