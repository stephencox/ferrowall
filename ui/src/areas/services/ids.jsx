// Services: Intrusion Detection (views/OPNsense/IDS/index.volt, policy.volt).
import { useEffect, useState, useTransition } from "react";
import { Info, RefreshCw, Trash2 } from "lucide-react";
import { getJson, postJson } from "../../lib/api.js";
import { Modal, useToast } from "../../components/ui.jsx";
import { ApplyButton, MultiSelect, MvcForm, MvcGrid, RecordGrid, ServiceBar, Tabs, col, formFields, message, readLeaf, useConfirm } from "./kit.jsx";
import { LogView } from "./logs.jsx";

const S = "/api/ids/settings";

function Notice({ text }) {
  return <div className="notice">{text}</div>;
}

function idsHide(values) {
  const hidden = [];
  for (const field of formFields("IDS/generalSettings")) {
    const classes = (field.style ?? "").split(/\s+/);
    if (classes.includes("detect_custom") && values["general.detect.Profile"] !== "custom") hidden.push(field.path);
    if (classes.includes("ids_mode") && !classes.includes(`ids_mode_${values["general.mode"]}`)) hidden.push(field.path);
  }
  return hidden;
}

function Settings({ onCron }) {
  return (
    <MvcForm
      get={`${S}/get`}
      set={`${S}/set`}
      root="ids"
      form="IDS/generalSettings"
      apply="/api/ids/service/reconfigure"
      mode="apply"
      hide={idsHide}
      onLoaded={(_, tree) => {
        // index.volt shows the link for any selected entry, the empty "None" one included.
        const cron = Object.entries(tree?.general?.UpdateCron ?? {}).find(([, option]) => Number(option?.selected));
        onCron(cron ? cron[0] : null);
      }}
    />
  );
}

function Download() {
  const toast = useToast();
  const [properties, setProperties] = useState(null);
  const [tick, setTick] = useState(0);
  const [busy, start] = useTransition();
  useEffect(() => {
    getJson(`${S}/get_rulesetproperties`).then((data) => setProperties(data?.properties ?? {})).catch(() => setProperties({}));
  }, []);
  return (
    <>
      <MvcGrid
        title="Rulesets"
        api={{ search: `${S}/list_rulesets`, get: `${S}/get_ruleset`, set: `${S}/set_ruleset`, toggle: `${S}/toggle_ruleset` }}
        record={null}
        form="IDS/dialogRuleset"
        noun="ruleset"
        reloadKey={tick}
        sortable={false}
        columns={[
          col("description", "Description"),
          col("modified_local", "Last updated", { render: (row) => row.modified_local ?? "not installed" }),
          { id: "enabled", label: "Enabled", visible: true, formatter: "boolean" },
        ]}
        rowActions={(row, { reload }) => (
          <Switch2 checked={row.enabled === "1"} onChange={async () => { await postJson(`${S}/toggle_ruleset/${row.filename}`); reload(); }} />
        )}
        idKey="filename"
        selectable={false}
      />
      {properties && Object.keys(properties).length ? (
        <section className="panel">
          <header className="panel-head">
            <h2>Settings</h2>
          </header>
          <div className="services-body">
            <table className="services-kv">
              <tbody>
                {Object.entries(properties).map(([key, value]) => (
                  <tr key={key}>
                    <td>{key}</td>
                    <td>
                      <input aria-label={key} value={value} onChange={(event) => setProperties((current) => ({ ...current, [key]: event.target.value }))} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            <button
              type="button"
              className="btn primary"
              disabled={busy}
              onClick={() =>
                start(async () => {
                  const data = await postJson(`${S}/set_rulesetproperties`, { properties });
                  toast(data?.result === "saved" ? "Settings saved." : message(data, "Save failed."), data?.result === "saved" ? "ok" : "bad");
                })
              }
            >
              Save
            </button>
          </div>
        </section>
      ) : null}
      <Notice text='Please use "Download & Update Rules" to fetch your initial ruleset, automatic updating can be scheduled after the first download.' />
      <div className="panel savebar">
        <span>Download the enabled rulesets and update the installed rules.</span>
        <div className="grow" />
        <ApplyButton url="/api/ids/service/update_rules" label="Download & Update Rules" onDone={() => setTick((v) => v + 1)} />
      </div>
    </>
  );
}

function Switch2({ checked, onChange }) {
  return (
    <button type="button" role="switch" aria-checked={checked} aria-label="Enabled" className={checked ? "switch on" : "switch"} onClick={onChange}>
      <span />
    </button>
  );
}

function RuleInfo({ sid, onClose, onSaved }) {
  const toast = useToast();
  const [info, setInfo] = useState(null);
  const [action, setAction] = useState("");
  const [enabled, setEnabled] = useState("0");
  useEffect(() => {
    getJson(`${S}/get_rule_info/${sid}`).then((data) => {
      setInfo(data ?? {});
      setAction(readLeaf(data?.action).value);
      setEnabled(String(data?.enabled ?? "0"));
    });
  }, [sid]);
  const skip = new Set(["action", "enabled", "reference", "reference_html"]);
  return (
    <Modal
      title="Rule details"
      onClose={onClose}
      wide
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>
            Close
          </button>
          <button
            type="button"
            className="btn primary"
            onClick={async () => {
              const data = await postJson(`${S}/set_rule/${sid}`, { action, enabled });
              if (data?.result !== "saved") toast(message(data, "Save failed."), "bad");
              else onSaved();
            }}
          >
            Save
          </button>
        </>
      }
    >
      {info ? (
        <table className="services-kv">
          <tbody>
            {Object.entries(info)
              .filter(([key]) => !skip.has(key))
              .map(([key, value]) => (
                <tr key={key}>
                  <th>{key}</th>
                  <td className="mono">{typeof value === "object" ? JSON.stringify(value) : String(value)}</td>
                </tr>
              ))}
            {info.reference_html ? (
              <tr>
                <th>reference</th>
                <td dangerouslySetInnerHTML={{ __html: info.reference_html }} />
              </tr>
            ) : null}
            <tr>
              <th>enabled</th>
              <td>
                <Switch2 checked={enabled === "1"} onChange={() => setEnabled(enabled === "1" ? "0" : "1")} />
              </td>
            </tr>
            <tr>
              <th>action</th>
              <td>
                <select aria-label="Action" value={action} onChange={(event) => setAction(event.target.value)}>
                  {readLeaf(info.action).options.map(([key, label]) => (
                    <option key={key} value={key}>
                      {label}
                    </option>
                  ))}
                </select>
              </td>
            </tr>
          </tbody>
        </table>
      ) : null}
    </Modal>
  );
}

function Rules() {
  const toast = useToast();
  const [metadata, setMetadata] = useState([]);
  const [filters, setFilters] = useState([]);
  const [tick, setTick] = useState(0);
  const [info, setInfo] = useState(null);
  const [picked, setPicked] = useState([]);
  useEffect(() => {
    getJson(`${S}/list_rule_metadata`).then((data) => {
      const all = { action: ["drop", "alert"], status: ["enabled", "disabled"], ...(data && !Array.isArray(data) ? data : {}) };
      const list = [];
      for (const [key, values] of Object.entries(all)) for (const value of values ?? []) list.push([`${key}\u0000${value}`, String(value).slice(0, 50), key]);
      setMetadata(list);
    });
  }, []);
  const params = {};
  for (const item of filters) {
    const [key, value] = item.split("\u0000");
    params[key] = params[key] ? `${params[key]},${value}` : value;
  }
  const bulk = (verb) => async () => {
    if (!picked.length) return;
    await postJson(`${S}/toggle_rule/${picked.join(",")}/${verb}`);
    toast("Changes will be active after apply.");
    setTick((v) => v + 1);
  };
  return (
    <>
      <RecordGrid
        url={`${S}/search_installed_rules`}
        params={params}
        reloadKey={tick}
        columns={[
          col("select", "", { sortable: false, render: (row) => <input type="checkbox" aria-label="Select rule" checked={picked.includes(String(row.sid))} onChange={() => setPicked((current) => (current.includes(String(row.sid)) ? current.filter((sid) => sid !== String(row.sid)) : [...current, String(row.sid)]))} /> }),
          col("sid", "sid"),
          col("action", "Action"),
          col("source", "Source"),
          col("classtype", "ClassType"),
          col("msg", "Message"),
          col("enabled", "Info / Enabled", {
            sortable: false,
            render: (row) => (
              <span className="services-toolbar">
                <button type="button" className="icon" title="Info" aria-label="Rule info" onClick={() => setInfo(row.sid)}>
                  <Info size={15} />
                </button>
                <Switch2 checked={String(row.enabled) === "1"} onChange={async () => { await postJson(`${S}/toggle_rule/${row.sid}`); setTick((v) => v + 1); }} />
              </span>
            ),
          }),
        ]}
        toolbar={
          <>
            <MultiSelect label="Filters" options={metadata} value={filters} onChange={setFilters} />
            <button type="button" className="btn small" title="Alert selected" onClick={bulk("alert")}>Alert</button>
            <button type="button" className="btn small" title="Drop selected" onClick={bulk("drop")}>Drop</button>
          </>
        }
      />
      <div className="panel savebar">
        <span>After changing settings, please remember to apply them with the button below</span>
        <div className="grow" />
        <ApplyButton url="/api/ids/service/reload_rules" />
      </div>
      {info ? <RuleInfo sid={info} onClose={() => setInfo(null)} onSaved={() => { setInfo(null); setTick((v) => v + 1); }} /> : null}
    </>
  );
}

function UserRules() {
  return (
    <>
      <MvcGrid
        api={{ search: `${S}/search_user_rule`, get: `${S}/get_user_rule`, set: `${S}/set_user_rule`, add: `${S}/add_user_rule`, del: `${S}/del_user_rule`, toggle: `${S}/toggle_user_rule` }}
        record="rule"
        form="IDS/dialogUserDefined"
        noun="rule"
        columns={[
          { id: "enabled", label: "Enabled", visible: true, formatter: "rowtoggle" },
          { id: "action", label: "Action", visible: true },
          { id: "description", label: "Description", visible: true },
        ]}
      />
      <div className="panel savebar">
        <span>After changing settings, please remember to apply them with the button below</span>
        <div className="grow" />
        <ApplyButton url="/api/ids/service/reload_rules" />
      </div>
    </>
  );
}

function Alerts({ names }) {
  const toast = useToast();
  const [ask, confirmNode] = useConfirm();
  const [logs, setLogs] = useState([]);
  const [file, setFile] = useState("none");
  const [phrase, setPhrase] = useState("");
  const [query, setQuery] = useState("");
  const [tick, setTick] = useState(0);
  const [detail, setDetail] = useState(null);
  const loadLogs = () =>
    getJson("/api/ids/service/get_alert_logs").then((data) => {
      const list = Array.isArray(data) ? data : [];
      setLogs(list);
      setFile(list[0]?.sequence === undefined ? "none" : String(list[0].sequence));
    });
  useEffect(() => {
    loadLogs();
  }, []);
  const current = logs.find((log) => String(log.sequence ?? "none") === file);
  const params = { searchPhrase: query, ...(file !== "none" ? { fileid: file } : {}) };
  return (
    <>
      <RecordGrid
        url="/api/ids/service/query_alerts"
        params={params}
        reloadKey={tick}
        sortable={false}
        pageSizes={[7, 50, 100, 250, 500, 1000, 5000]}
        columns={[
          col("timestamp", "Timestamp"),
          col("alert_sid", "SID"),
          col("alert_action", "Action"),
          col("in_iface", "Interface", { render: (row) => names[row.in_iface] ?? row.in_iface }),
          col("src_ip", "Source"),
          col("src_port", "Port"),
          col("dest_ip", "Destination"),
          col("dest_port", "Port"),
          col("alert", "Alert"),
          col("info", "Info", { sortable: false, render: (row) => <button type="button" className="icon" aria-label="View" title="View" onClick={() => getJson(`/api/ids/service/get_alert_info/${row.filepos}/${row.fileid}`).then(setDetail)}><Info size={15} /></button> }),
        ]}
        toolbar={
          <>
            <select aria-label="Alert log" value={file} onChange={(event) => setFile(event.target.value)}>
              {logs.map((log) => (
                <option key={String(log.sequence ?? "none")} value={String(log.sequence ?? "none")}>
                  {log.modified}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="icon danger"
              title="Delete Alert Log"
              aria-label="Delete Alert Log"
              onClick={() =>
                current &&
                ask({
                  title: `Remove log file: ${current.modified}`,
                  text: "Removing this file will cleanup disk space, but cannot be undone.",
                  yes: "Yes",
                  onYes: async () => {
                    await postJson("/api/ids/service/drop_alert_log", { filename: current.filename });
                    toast("Log removed.");
                    loadLogs();
                  },
                })
              }
            >
              <Trash2 size={15} />
            </button>
            <input aria-label="Search alerts" placeholder="Search" value={phrase} onChange={(event) => setPhrase(event.target.value)} onKeyDown={(event) => event.key === "Enter" && setQuery(phrase)} />
            <button type="button" className="icon" title="Query" aria-label="Query" onClick={() => { setQuery(phrase); setTick((v) => v + 1); }}>
              <RefreshCw size={15} />
            </button>
          </>
        }
      />
      {detail ? (
        <Modal title="Alert info" onClose={() => setDetail(null)} wide>
          <pre className="services-pre">{JSON.stringify(detail, null, 2)}</pre>
        </Modal>
      ) : null}
      {confirmNode}
    </>
  );
}

/** PHP page links in server-made HTML (`/ui/ids/policy#rules`) as this UI's routes (`#/ui/ids/policy!rules`). */
function uiLinks(html) {
  return String(html).replace(/href=(['"])\/(ui\/[^'"#]*)(?:#([^'"]*))?\1/g, (_, quote, path, tab) => `href=${quote}#/${path}${tab ? `!${tab}` : ""}${quote}`);
}

export function IdsAdmin() {
  const [cron, setCron] = useState(null);
  const [names, setNames] = useState({});
  const [warning, setWarning] = useState(null);
  useEffect(() => {
    getJson("/api/diagnostics/interface/get_interface_names").then((data) => setNames(data ?? {})).catch(() => {});
    getJson(`${S}/check_policy_rule`).then((data) => data?.status === "warning" && setWarning(data.message)).catch(() => {});
  }, []);
  return (
    <>
      <ServiceBar module="ids" />
      {warning ? <div className="notice" dangerouslySetInnerHTML={{ __html: uiLinks(warning) }} /> : null}
      <Tabs
        hashTabs
        tabs={[
          { id: "settings", label: "Settings", render: () => <Settings onCron={setCron} /> },
          { id: "download_settings", label: "Download", render: () => <Download /> },
          { id: "rules", label: "Rules", render: () => <Rules /> },
          { id: "userrules", label: "User defined", render: () => <UserRules /> },
          { id: "alerts", label: "Alerts", render: () => <Alerts names={names} /> },
        ]}
      />
      {cron !== null ? (
        <p className="small">
          <a href={`#/ui/cron/item/open/${cron}`}>Schedule</a>
        </p>
      ) : null}
    </>
  );
}

function PolicyContent({ node, value, onChange }) {
  const options = node && typeof node === "object" ? Object.entries(node).filter(([key]) => key !== "") : [];
  const chosen = value ? value.split(",").filter(Boolean) : [];
  const sections = {};
  for (const [key, option] of options.sort(([a], [b]) => a.localeCompare(b))) (sections[key.split(".")[0]] ??= []).push([key, String(option.value)]);
  return (
    <div className="field">
      <div className="field-label">
        <label>Rules</label>
      </div>
      <div className="field-control services-toolbar">
        {Object.entries(sections).map(([section, list]) => (
          <div key={section}>
            <strong className="small">{section}</strong>
            <MultiSelect
              label={section}
              options={list}
              value={chosen.filter((key) => key.startsWith(`${section}.`))}
              onChange={(next) => onChange([...chosen.filter((key) => !key.startsWith(`${section}.`)), ...next].join(","))}
            />
          </div>
        ))}
      </div>
    </div>
  );
}

export function IdsPolicy() {
  const apply = "/api/ids/service/reconfigure";
  return (
    <>
      <ServiceBar module="ids" />
      <Tabs
        hashTabs
        tabs={[
          {
            id: "policies",
            label: "Policies",
            render: () => (
              <MvcGrid
                api={{ search: `${S}/search_policy`, get: `${S}/get_policy`, set: `${S}/set_policy`, add: `${S}/add_policy`, del: `${S}/del_policy`, toggle: `${S}/toggle_policy` }}
                record="policy"
                form="IDS/dialogPolicy"
                noun="policy"
                dialogTitle="Rule details"
                apply={apply}
                custom={{ content: (props) => <PolicyContent {...props} /> }}
              />
            ),
          },
          {
            id: "rules",
            label: "Rule adjustments",
            render: () => (
              <MvcGrid
                api={{ search: `${S}/search_policy_rule`, get: `${S}/get_policy_rule`, set: `${S}/set_policy_rule`, add: `${S}/add_policy_rule`, del: `${S}/del_policy_rule`, toggle: `${S}/toggle_policy_rule` }}
                record="rule"
                form="IDS/dialogPolicyRule"
                noun="rule adjustment"
                apply={apply}
              />
            ),
          },
        ]}
      />
      <div className="panel savebar">
        <span>Apply the saved policies.</span>
        <div className="grow" />
        <ApplyButton url={apply} />
      </div>
    </>
  );
}

export const SuricataLog = () => <LogView scope="suricata" />;
