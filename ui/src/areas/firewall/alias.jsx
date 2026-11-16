// Firewall: Aliases (alias.volt) and Firewall: Diagnostics: Aliases (alias_util.volt).
import { useEffect, useMemo, useRef, useState, useTransition } from "react";
import { CloudDownload, CloudUpload, CopyPlus, Info, LoaderCircle, Pencil, Plus, RefreshCw, Search, Trash2 } from "lucide-react";
import { Modal, Switch, useToast } from "../../components/ui.jsx";
import { failure, getJson, postJson } from "../../lib/api.js";
import { BootGrid, DirtyBanner, FieldRow, MultiSelect, Tabs, errorFor, flattenRecord, useApi } from "./kit.jsx";
import { urlTab, useRouteParts } from "../../lib/router.js";
import "./alias/alias.css";

const ALIAS_TYPES = [
  ["host", "Host(s)"],
  ["network", "Network(s)"],
  ["port", "Port(s)"],
  ["url", "URL (IPs)"],
  ["urltable", "URL Table (IPs)"],
  ["urljson", "URL Table in JSON format (IPs)"],
  ["geoip", "GeoIP"],
  ["networkgroup", "Network group"],
  ["mac", "MAC address"],
  ["asn", "BGP ASN"],
  ["dynipv6host", "Dynamic IPv6 Host"],
  ["authgroup", "(OpenVPN) user groups"],
  ["internal", "Internal (automatic)"],
  ["external", "External (advanced)"],
];

const aliasApi = {
  search: "/api/firewall/alias/search_item",
  del: "/api/firewall/alias/del_item",
  toggle: "/api/firewall/alias/toggle_item",
};

// Internal aliases (bogons, __lan_network, ...) carry their name as uuid.
const generated = (row) => !String(row.uuid).includes("-");

const COLUMNS = [
  { id: "enabled", label: "Enabled", formatter: "aliastoggle", width: 80 },
  { id: "name", label: "Name", formatter: "name" },
  { id: "type", label: "Type" },
  { id: "description", label: "Description" },
  { id: "content", label: "Content", formatter: "alias_content" },
  { id: "expire", label: "Expire" },
  { id: "current_items", label: "Loaded#" },
  { id: "last_updated", label: "Last updated", formatter: "timestamp", width: 150 },
  { id: "eval_nomatch", label: "Unmatched", visible: false },
  { id: "eval_match", label: "Matched" },
  { id: "in_block_p", label: "In block pkt" },
  { id: "in_block_b", label: "In block bytes", visible: false },
  { id: "in_pass_p", label: "In pass pkt" },
  { id: "in_pass_b", label: "In pass bytes", visible: false },
  { id: "out_block_p", label: "Out block pkt", visible: false },
  { id: "out_block_b", label: "Out block bytes", visible: false },
  { id: "out_pass_p", label: "Out pass pkt", visible: false },
  { id: "out_pass_b", label: "Out pass bytes", visible: false },
];

function TableStat({ version }) {
  const { data } = useApi("/api/firewall/alias/get_table_size", { deps: [version] });
  if (!data || !data.size) return <span className="tag quiet">loading data..</span>;
  const perc = Math.round((100 * data.used) / data.size);
  const color = perc > 50 ? "orangered" : perc > 30 ? "yellowgreen" : "greenyellow";
  return (
    <div className="alias-stat" title="Current Tables Entries/Firewall Maximum Table Entries">
      <Info size={14} />
      <div className="alias-bar" role="meter" aria-valuenow={perc} aria-valuemin={0} aria-valuemax={100}>
        <span style={{ width: `${perc}%`, background: color }} />
        <em>{`${perc}% (${data.used}/${data.size})`}</em>
      </div>
    </div>
  );
}

function download(name, text) {
  const blob = new Blob([text], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  document.body.appendChild(link);
  link.click();
  link.remove();
  URL.revokeObjectURL(url);
}

function ImportDialog({ onClose, onDone }) {
  const toast = useToast();
  const [errors, setErrors] = useState(null);
  const [pending, start] = useTransition();
  const file = useRef(null);
  function upload() {
    const picked = file.current?.files?.[0];
    if (!picked) return;
    const reader = new FileReader();
    reader.onload = () => {
      let data;
      try {
        data = JSON.parse(String(reader.result));
      } catch (error) {
        setErrors({ "*": String(error) });
        return;
      }
      start(async () => {
        const response = await postJson("/api/firewall/alias/import", { data });
        if (response?.validations) setErrors(response.validations);
        else if (response?.status === "ok") {
          toast(`Imported: ${response.new} new, ${response.existing} existing.`);
          onDone();
        } else toast(failure(response, "Import failed."), "bad");
      });
    };
    reader.readAsText(picked);
  }
  return (
    <Modal
      title="Import aliases"
      onClose={onClose}
      footer={
        <>
          <div className="grow" />
          <button type="button" className="btn primary" onClick={upload} disabled={pending} aria-label="Upload">
            {pending ? <LoaderCircle size={15} className="spin" /> : <CloudUpload size={15} />} Upload
          </button>
          <button type="button" className="btn" onClick={onClose}>Close</button>
        </>
      }
    >
      <input type="file" ref={file} accept=".json,application/json" onClick={(event) => { event.target.value = null; }} />
      {errors ? (
        <table className="alias-errors">
          <thead><tr><th>source</th><th>message</th></tr></thead>
          <tbody>{Object.entries(errors).map(([key, message]) => <tr key={key}><td>{key}</td><td>{String(message)}</td></tr>)}</tbody>
          <tfoot><tr><td colSpan={2}>Please note that none of the aliases provided are imported due to the errors above</td></tr></tfoot>
        </table>
      ) : null}
    </Modal>
  );
}

// ---------- alias dialog ----------

function GeoipPicker({ value, onChange, countries }) {
  const selected = new Set(value ? value.split("\n").filter(Boolean) : []);
  const regions = useMemo(() => {
    const out = {};
    for (const [code, item] of Object.entries(countries ?? {})) {
      if (item.region == null) continue;
      (out[item.region] ??= []).push([code, item.name]);
    }
    return Object.keys(out).sort().map((region) => [region, out[region]]);
  }, [countries]);
  const set = (next) => onChange([...next].join("\n"));
  return (
    <table className="alias-geoip">
      <thead><tr><th>Region</th><th>Countries</th></tr></thead>
      <tbody>
        {regions.map(([region, list]) => {
          const picked = list.filter(([code]) => selected.has(code)).length;
          return (
            <tr key={region}>
              <td>{region}</td>
              <td>
                <MultiSelect
                  id={`geoip-${region}`}
                  value={list.filter(([code]) => selected.has(code)).map(([code]) => code).join(",")}
                  options={list.map(([key, label]) => ({ key, label }))}
                  onChange={(text) => {
                    const next = new Set([...selected].filter((code) => !list.some(([c]) => c === code)));
                    text.split(",").filter(Boolean).forEach((code) => next.add(code));
                    set(next);
                  }}
                />
                <div className="alias-geo-tools">
                  <button type="button" className="btn alias-small" onClick={() => set(new Set([...selected, ...list.map(([code]) => code)]))}>Select all</button>
                  <button type="button" className="btn alias-small" onClick={() => set(new Set([...selected].filter((code) => !list.some(([c]) => c === code))))}>Select none</button>
                  {picked ? <span className="faint small">{`${picked} out of ${list.length} selected`}</span> : null}
                </div>
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

function ContentEditor({ type, state, onChange, lists }) {
  const [text, setText] = useState(false);
  const value = state?.value ?? "";
  const lines = value ? value.split("\n").filter((line) => line !== "") : [];
  const toolbar = (
    <div className="alias-content-tools">
      <button type="button" className="alias-link danger" onClick={() => onChange("")}>Clear All</button>
      <button type="button" className="alias-link" onClick={() => navigator.clipboard?.writeText(lines.join("\n"))}>Copy</button>
      <button type="button" className="alias-link" onClick={() => setText(!text)}>{text ? "Back" : "Text"}</button>
    </div>
  );
  if (type === "geoip") return <GeoipPicker value={value} onChange={onChange} countries={lists.countries} />;
  if (type === "networkgroup" || type === "authgroup") {
    const source = type === "networkgroup" ? lists.networks : lists.groups;
    const options = Object.entries(source ?? {}).map(([key, item]) => ({ key, label: item.name + (item.description ? ` — ${item.description}` : "") }));
    return (
      <>
        <MultiSelect id="alias-group-content" value={lines.join(",")} options={options} onChange={(next) => onChange(next.split(",").filter(Boolean).join("\n"))} />
        <div className="alias-content-tools"><button type="button" className="alias-link danger" onClick={() => onChange("")}>Clear All</button></div>
      </>
    );
  }
  if (text) {
    return (
      <>
        <textarea rows={8} value={lines.join("\n")} onChange={(event) => onChange(event.target.value)} spellCheck={false} />
        {toolbar}
      </>
    );
  }
  // tokenizer over the stored list; known aliases are offered as suggestions
  const options = state?.options?.filter((opt) => opt.key !== "" && !opt.selected).map((opt) => ({ key: opt.key, label: opt.key })) ?? [];
  return (
    <>
      <MultiSelect id="alias-content" value={lines.join(",")} options={options} allowNew onChange={(next) => onChange(next.split(",").filter(Boolean).join("\n"))} placeholder="Type or paste and press Enter" />
      {toolbar}
    </>
  );
}

function freqParts(value) {
  if (value === "" || value == null || Number.isNaN(parseFloat(value))) return ["", ""];
  const freq = parseFloat(value);
  return [String(parseInt(value, 10)), ((freq - parseInt(value, 10)) * 24.0).toFixed(2)];
}

function AliasDialog({ uuid, copy, onClose, onSaved, lists }) {
  const toast = useToast();
  const [record, setRecord] = useState(null);
  const [errors, setErrors] = useState({});
  const [fullHelp, setFullHelp] = useState(false);
  const [pending, start] = useTransition();
  const [freq, setFreq] = useState(["", ""]);

  useEffect(() => {
    let live = true;
    getJson(uuid ? `/api/firewall/alias/get_item/${uuid}` : "/api/firewall/alias/get_item").then((data) => {
      if (!live) return;
      const flat = flattenRecord(data?.alias ?? {}, "alias");
      // content: the stored lines are the selected keys (AliasContentField)
      const content = data?.alias?.content ?? {};
      const stored = Object.entries(content).filter(([, item]) => Number(item.selected) === 1 && item.value !== "").map(([key]) => key);
      flat["alias.content"] = { value: stored.join("\n"), options: Object.entries(content).map(([key, item]) => ({ key, label: item.value, selected: Number(item.selected) === 1, description: item.description })) };
      if (copy) flat["alias.name"] = { value: "" };
      setRecord(flat);
      setFreq(freqParts(flat["alias.updatefreq"]?.value));
    });
    return () => {
      live = false;
    };
  }, [uuid, copy]);

  if (!record) return <Modal title="Edit Alias" onClose={onClose}><div className="skeleton"><span /><span /><span /></div></Modal>;
  const value = (key) => record[`alias.${key}`]?.value ?? "";
  const change = (key, next) => setRecord((current) => ({ ...current, [`alias.${key}`]: { ...(current[`alias.${key}`] ?? {}), value: next } }));
  const type = value("type");
  const row = (key, label, help, control) => (
    <FieldRow key={key} field={{ id: `alias.${key}`, label, help }} state={record[`alias.${key}`]} onChange={(next) => change(key, next)} error={errorFor(errors, `alias.${key}`)} showHelp={fullHelp}>
      {control}
    </FieldRow>
  );
  const select = (key, extra = {}) => {
    const options = record[`alias.${key}`]?.options ?? [];
    return (
      <select id={`fw-alias_${key}`} value={value(key)} onChange={(event) => change(key, event.target.value)} {...extra}>
        {options.map((opt) => <option key={opt.key} value={opt.key}>{opt.label}</option>)}
      </select>
    );
  };
  const showUpdate = ["urljson", "urltable", "host"].includes(type);
  const showAuth = ["urljson", "urltable", "host", "url"].includes(type);
  const auth = value("authtype");

  function updateFreq(days, hours) {
    setFreq([days, hours]);
    let total = 0;
    if (days.trim() !== "") total = parseFloat(days);
    if (hours.trim() !== "") total += parseFloat(hours) / 24.0;
    change("updatefreq", total && !Number.isNaN(total) ? String(total) : "");
  }

  function save(event) {
    event.preventDefault();
    const payload = {};
    for (const [path, state] of Object.entries(record)) {
      const key = path.slice("alias.".length);
      if (key.includes(".")) continue;
      if (["current_items", "last_updated", "eval_nomatch", "eval_match", "in_block_p", "in_block_b", "in_pass_p", "in_pass_b", "out_block_p", "out_block_b", "out_pass_p", "out_pass_b"].includes(key)) continue;
      payload[key] = state.value ?? "";
    }
    start(async () => {
      const url = uuid && !copy ? `/api/firewall/alias/set_item/${uuid}` : "/api/firewall/alias/add_item";
      const response = await postJson(url, { alias: payload });
      if (response?.result !== "saved") {
        setErrors(response?.validations ?? {});
        toast(failure(response, "Save failed."), "bad");
        return;
      }
      onSaved();
    });
  }

  return (
    <Modal
      title="Edit Alias"
      onClose={onClose}
      wide
      footer={
        <>
          <label className="inline-switch"><Switch checked={fullHelp} label="full help" onChange={setFullHelp} /> full help</label>
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>Cancel</button>
          <button type="submit" form="fw-alias-dialog" className="btn primary" disabled={pending}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} Save
          </button>
        </>
      }
    >
      <form id="fw-alias-dialog" className="dialog-form" onSubmit={save}>
        {row("enabled", "Enabled", "Enable this alias", <Switch id="fw-alias_enabled" checked={value("enabled") === "1"} label="Enabled" onChange={(next) => change("enabled", next ? "1" : "0")} />)}
        {row("name", "Name", "The name must start with a letter or single underscore, be less than 32 characters and only consist of alphanumeric characters or underscores. Aliases can be nested using this name.", <input id="fw-alias_name" value={value("name")} onChange={(event) => change("name", event.target.value)} spellCheck={false} />)}
        {row("type", "Type", null, (
          <div className="fw-toolbar">
            {select("type")}
            {type === "geoip" || type === "asn" ? (
              <MultiSelect id="fw-alias_proto" value={value("proto")} options={(record["alias.proto"]?.options ?? []).filter((opt) => opt.key)} onChange={(next) => change("proto", next)} placeholder="IPv4, IPv6" />
            ) : null}
          </div>
        ))}
        {row("categories", "Categories", "For grouping purposes you may select multiple groups here to organize items.", (
          <MultiSelect id="fw-alias_categories" value={value("categories")} options={(record["alias.categories"]?.options ?? []).filter((opt) => opt.key)} onChange={(next) => change("categories", next)} />
        ))}
        {showUpdate
          ? row("updatefreq", "Refresh Frequency", "The frequency that the list will be refreshed, in days + hours, so 1 day and 8 hours means the alias will be refreshed after 32 hours. When empty the types defaults will be used, which could also be single shot.", (
              <div className="fw-toolbar alias-freq">
                <label>Days <input value={freq[0]} onChange={(event) => updateFreq(event.target.value, freq[1])} /></label>
                <label>Hours <input value={freq[1]} onChange={(event) => updateFreq(freq[0], event.target.value)} /></label>
              </div>
            ))
          : null}
        {type !== "internal" && type !== "external"
          ? row("content", "Content", null, <ContentEditor type={type} state={record["alias.content"]} onChange={(next) => change("content", next)} lists={lists} />)
          : null}
        {type === "urljson"
          ? row("path_expression", "Path expression", "Simplified expression to select a field inside a container, a dot [.] is used as field separator (e.g. container.fieldname). Expressions using the jq language are also supported.", <input value={value("path_expression")} onChange={(event) => change("path_expression", event.target.value)} />)
          : null}
        {showAuth
          ? row("authtype", "Authorization", "If the remote server enforces authorization, you can specify the authorization type here.", (
              <div className="alias-auth">
                {select("authtype")}
                {auth === "Basic" || auth === "Header" ? <input placeholder={auth === "Basic" ? "Username" : "HTTP Header"} value={value("username")} onChange={(event) => change("username", event.target.value)} /> : null}
                {auth ? <input type="password" autoComplete="new-password" placeholder={auth === "Basic" ? "Password" : "API token"} value={value("password")} onChange={(event) => change("password", event.target.value)} /> : null}
              </div>
            ))
          : null}
        {type === "dynipv6host" ? row("interface", "Interface", "Select the interface for the V6 dynamic IP", select("interface")) : null}
        {type !== "port"
          ? row("counters", "Statistics", "Maintain a set of counters for each table entry", <Switch checked={value("counters") === "1"} label="Statistics" onChange={(next) => change("counters", next ? "1" : "0")} />)
          : null}
        {type === "external" ? row("expire", "Expire", "Time in seconds after which addresses are purged from the alias when not being used.", <input value={value("expire")} onChange={(event) => change("expire", event.target.value)} />) : null}
        {row("description", "Description", "You may enter a description here for your reference (not parsed).", <input value={value("description")} onChange={(event) => change("description", event.target.value)} />)}
      </form>
    </Modal>
  );
}

// ---------- GeoIP settings ----------

function GeoipSettings({ onSaved, data }) {
  const [url, setUrl] = useState(null);
  const [error, setError] = useState("");
  const geoip = data?.alias?.geoip ?? {};
  useEffect(() => {
    if (data) setUrl(geoip.url ?? "");
  }, [data]);
  if (!data) return <section className="panel"><div className="skeleton"><span /><span /></div></section>;
  return (
    <section className="panel">
      <form className="dialog-form fw-section" onSubmit={(event) => event.preventDefault()}>
        <FieldRow field={{ id: "alias.geoip.timestamp", label: "Last updated", type: "info", help: "Last updated timestamp. This is the time the vendor created the lists." }} state={{ value: geoip.timestamp ?? "" }} />
        <FieldRow field={{ id: "alias.geoip.address_count", label: "Total number of ranges", type: "info", help: "Total number of entries in downloaded set." }} state={{ value: String(geoip.address_count ?? "") }} />
        <FieldRow field={{ id: "alias.geoip.url", label: "Url", help: "Location to fetch geoip address ranges from. Refer to the OPNsense documentation for further details" }} error={error}>
          <input id="fw-alias_geoip_url" value={url ?? ""} onChange={(event) => { setUrl(event.target.value); onSaved({ url: event.target.value, setError }); }} spellCheck={false} />
        </FieldRow>
      </form>
    </section>
  );
}

// ---------- page ----------

export function FirewallAliases() {
  const toast = useToast();
  // alias.volt: `$('a[href="' + window.location.hash + '"]').click()`, else #aliases.
  const [tab, setTab] = useState(() => urlTab(["aliases", "geoip", "actions"], "aliases"));
  const [types, setTypes] = useState("");
  const [cats, setCats] = useState("");
  const [editing, setEditing] = useState(null);
  const [importing, setImporting] = useState(false);
  const [reloadKey, setReloadKey] = useState(0);
  const [dirty, setDirty] = useState(false);
  const [selectedIds, setSelectedIds] = useState([]);
  const geoDraft = useRef(null);
  // /ui/firewall/alias/index/<name> (AliasController::indexAction($selected)): open that alias.
  const linked = useRouteParts();
  useEffect(() => {
    const match = linked.path.match(/^\/ui\/firewall\/alias\/index\/(.+)$/);
    if (!match) return;
    // alias.volt clicks a clone of the first `.command-edit` button with that row id: it opens
    // any alias (also bogons) once the grid shows a user alias, and nothing when it shows none.
    Promise.all([
      getJson(`/api/firewall/alias/get_alias_uuid/${encodeURIComponent(match[1])}`),
      postJson("/api/firewall/alias/search_item", { current: 1, rowCount: 50, sort: {}, searchPhrase: "" }),
    ])
      .then(([data, grid]) => {
        const editable = (grid?.rows ?? []).some((row) => String(row.uuid).includes("-"));
        if (data?.uuid !== undefined && editable) setEditing({ uuid: data.uuid });
      })
      .catch(() => {});
  }, [linked.path]);
  // The URL stays as it is, as on the PHP page.
  const closeEditor = () => setEditing(null);
  const { data: categories } = useApi("/api/firewall/alias/list_categories", { method: "POST", deps: [reloadKey] });
  const { data: countries } = useApi("/api/firewall/alias/list_countries");
  const { data: groups } = useApi("/api/firewall/alias/list_user_groups");
  const { data: networks } = useApi("/api/firewall/alias/list_network_aliases", { deps: [reloadKey] });
  // loadSettings(): the GeoIP form is read on page load, as PHP's mapDataToFormUI does
  const { data: geo } = useApi("/api/firewall/alias/get_geo_ip", { deps: [reloadKey] });
  const geoip = geo?.alias?.geoip ?? {};
  const [geoNotice, setGeoNotice] = useState(true);
  const catRows = categories?.rows ?? [];
  const lists = { countries, groups, networks };
  const reload = () => {
    setReloadKey((v) => v + 1);
    setDirty(true);
  };
  const params = {};
  if (types) params.type = types.split(",");
  if (cats) params.category = cats.split(",");

  // #exportbtn: ajaxCall POST with the selected rows as `ids` (none selected: full dump).
  async function exportAll() {
    const data = await postJson("/api/firewall/alias/export", selectedIds.length ? { ids: selectedIds } : {}).catch(() => null);
    if (data?.aliases) download("aliases.json", JSON.stringify(data, null, 2));
    else toast("Export failed.", "bad");
  }

  // Apply: save the GeoIP form first (saveFormToEndpoint), then reconfigure.
  async function beforeApply() {
    const draft = geoDraft.current;
    if (!draft) return true;
    const response = await postJson("/api/firewall/alias/set", { alias: { geoip: { url: draft.url } } });
    if (response?.result !== "saved") {
      draft.setError(errorFor(response?.validations, "alias.geoip.url"));
      toast(failure(response, "Save failed."), "bad");
      return false;
    }
    draft.setError("");
    geoDraft.current = null;
    return true;
  }

  return (
    <>
      <div className="alias-head">
        <TableStat version={reloadKey} />
      </div>
      <Tabs
        tabs={[
          { id: "aliases", label: "Aliases" },
          { id: "geoip", label: "GeoIP settings" },
          { id: "actions", label: "Actions" },
        ]}
        active={tab}
        onChange={(next) => {
          setTab(next);
          window.history.replaceState(null, "", `${window.location.pathname}${window.location.search}#/ui/firewall/alias`);
        }}
      />
      {dirty ? <DirtyBanner url="/api/firewall/alias/reconfigure" onDone={() => setDirty(false)} /> : null}
      {tab === "aliases" ? (
        <BootGrid
          api={aliasApi}
          columns={COLUMNS}
          rowCount={50}
          params={params}
          reloadKey={reloadKey}
          onChanged={() => setDirty(true)}
          onSelection={setSelectedIds}
          noCommands={generated}
          toolbar={
            <div className="fw-toolbar">
              <MultiSelect id="alias-type-filter" value={types} options={ALIAS_TYPES.map(([key, label]) => ({ key, label }))} onChange={setTypes} placeholder="Filter type" />
              <MultiSelect
                id="alias-category-filter"
                value={cats}
                options={catRows.map((row) => ({ key: row.uuid, label: row.used ? `${row.name} (${row.used})` : row.name }))}
                onChange={setCats}
                placeholder="Categories"
              />
            </div>
          }
          formatters={{
            aliastoggle: (value, row, col, { toggle }) =>
              generated(row) ? <Switch checked label="Enabled" disabled onChange={() => {}} /> : <Switch checked={value === "1"} label="Enabled" onChange={() => toggle(row)} />,
            name: (value, row) => (
              <span>
                {value}{" "}
                {(row.categories_uuid ?? []).map((uuid) => {
                  const cat = catRows.find((item) => item.uuid === uuid);
                  return cat ? <i key={uuid} className="fw-dot" style={{ background: `#${cat.color || "31708f"}` }} title={cat.name} /> : null;
                })}
              </span>
            ),
            timestamp: (value) => (value && String(value).includes(".") ? String(value).split(".")[0].replace("T", " ") : value),
            alias_content: (value, row) =>
              ["internal", "external", "authgroup"].includes(row.type) ? <strong><small>dynamic</small></strong> : <span className="alias-content-cell">{String(value ?? "").split("\n").join(", ")}</span>,
          }}
          commands={[
            { title: "Edit", icon: Pencil, onClick: (row) => setEditing({ uuid: row.uuid }) },
            { title: "Clone", icon: CopyPlus, onClick: (row) => setEditing({ uuid: row.uuid, copy: true }) },
          ]}
          footer={
            <>
              <button type="button" className="btn primary" onClick={() => setEditing({ uuid: null })}><Plus size={15} /> Add</button>
              <button type="button" className="icon" title="download" aria-label="download" onClick={exportAll}><CloudDownload size={16} /></button>
              <button type="button" className="icon" title="upload" aria-label="upload" onClick={() => setImporting(true)}><CloudUpload size={16} /></button>
            </>
          }
        />
      ) : null}
      {tab === "geoip" ? <GeoipSettings data={geo} onSaved={(draft) => { geoDraft.current = draft; }} /> : null}
      {geoNotice && geoip.usages && !geoip.subscription && !geoip.address_count ? (
        <Modal title="GeoIP" onClose={() => setGeoNotice(false)} footer={<><div className="grow" /><button type="button" className="btn" onClick={() => setGeoNotice(false)}>Close</button></>}>
          <p>In order to use GeoIP, you need to configure a source in the GeoIP settings tab</p>
        </Modal>
      ) : null}
      {tab === "actions" ? (
        <section className="panel fw-section alias-actions">
          <ActionButton url="/api/firewall/alias/update/geoip" label="Update GeoIP" />
          <ActionButton url="/api/firewall/alias/update/bogons" label="Update bogons" />
        </section>
      ) : null}
      {tab !== "actions" ? (
        <section className="panel fw-section">
          <AliasApply before={beforeApply} onDone={() => { setDirty(false); setReloadKey((v) => v + 1); }} dirty={dirty} />
        </section>
      ) : null}
      {editing ? <AliasDialog uuid={editing.uuid} copy={editing.copy} lists={lists} onClose={closeEditor} onSaved={() => { closeEditor(); reload(); }} /> : null}
      {importing ? <ImportDialog onClose={() => setImporting(false)} onDone={() => { setImporting(false); reload(); }} /> : null}
    </>
  );
}

/** base_apply_button with onPreAction: save the GeoIP form, then `reconfigure`. */
function AliasApply({ before, onDone, dirty }) {
  const toast = useToast();
  const [pending, start] = useTransition();
  return (
    <button
      type="button"
      className={dirty ? "btn primary" : "btn"}
      disabled={pending}
      onClick={() => start(async () => {
        if (!(await before())) return;
        const data = await postJson("/api/firewall/alias/reconfigure");
        if (data?.status === "ok") {
          toast("Changes applied.");
          onDone();
        } else toast(failure(data, "Apply failed."), "bad");
      })}
    >
      {pending ? <LoaderCircle size={15} className="spin" /> : null} Apply
    </button>
  );
}

function ActionButton({ url, label }) {
  const toast = useToast();
  const [pending, start] = useTransition();
  return (
    <button
      type="button"
      className="btn primary"
      disabled={pending}
      onClick={() => start(async () => {
        const data = await postJson(url);
        if (data?.status === "ok") toast(data.message ?? "Done.");
        else toast(failure(data, `Error ${label.toLowerCase()}`), "bad");
      })}
    >
      {pending ? <LoaderCircle size={15} className="spin" /> : null} {label}
    </button>
  );
}

// ---------- Firewall: Diagnostics: Aliases ----------

function FindReferences({ onClose, onPick }) {
  const [ip, setIp] = useState("");
  const [result, setResult] = useState(null);
  const [pending, start] = useTransition();
  const search = () =>
    start(async () => {
      const data = await postJson("/api/firewall/alias_util/find_references", { ip });
      setResult(data ?? {});
    });
  return (
    <Modal title="Find references" onClose={onClose} footer={<><div className="grow" /><button type="button" className="btn primary" onClick={onClose}>Close</button></>}>
      <p>Enter an IP address to show in which aliases it is used.</p>
      <div className="fw-toolbar">
        <input value={ip} onChange={(event) => setIp(event.target.value)} onKeyDown={(event) => event.key === "Enter" && search()} aria-label="IP address" />
        <button type="button" className="icon" onClick={search} aria-label="Search" disabled={pending}>
          {pending ? <LoaderCircle size={15} className="spin" /> : <Search size={15} />}
        </button>
      </div>
      {result ? (
        result.status !== "ok" ? (
          <div className="notice bad"><p>{`Error while fetching matching aliases: ${result.status ?? ""}`}</p></div>
        ) : !result.matches || !result.matches.length ? (
          <div className="notice"><p>No matches for this IP.</p></div>
        ) : (
          <ul className="alias-matches">
            {result.matches.map((alias) => (
              <li key={alias}><button type="button" className="alias-link" onClick={() => onPick(alias)}>{alias}</button></li>
            ))}
          </ul>
        )
      ) : null}
    </Modal>
  );
}

export function FirewallAliasUtil() {
  const toast = useToast();
  const { data: tables } = useApi("/api/firewall/alias_util/aliases");
  const [table, setTable] = useState("");
  const [address, setAddress] = useState("");
  const [version, setVersion] = useState(0);
  const [finding, setFinding] = useState(false);
  const list = Array.isArray(tables) ? tables : [];
  const current = table || list[0] || "";
  const refresh = () => setVersion((v) => v + 1);

  async function flush() {
    if (!window.confirm("Do you really want to flush this table?")) return;
    await postJson(`/api/firewall/alias_util/flush/${encodeURIComponent(current)}`);
    refresh();
  }
  async function quickAdd() {
    const data = await postJson(`/api/firewall/alias_util/add/${encodeURIComponent(current)}`, { address });
    if (data?.status !== "done") toast(data?.status_msg || data?.status || "Add failed.", "bad");
    setAddress("");
    refresh();
  }

  return (
    <>
      <section className="panel fw-section alias-util-head">
        <div className="fw-toolbar">
          <select value={current} onChange={(event) => setTable(event.target.value)} aria-label="Alias table">
            {list.map((name) => <option key={name} value={name}>{name}</option>)}
          </select>
          <button type="button" className="icon" aria-label="Refresh" title="Refresh" onClick={refresh}><RefreshCw size={15} /></button>
          <button type="button" className="btn" onClick={flush} disabled={!current}>Flush</button>
        </div>
        <div className="fw-toolbar">
          <button type="button" className="icon" aria-label="Quick add" onClick={quickAdd} disabled={!current}><Plus size={15} /></button>
          <input value={address} placeholder="Quick add address" onChange={(event) => setAddress(event.target.value)} onKeyDown={(event) => event.key === "Enter" && quickAdd()} />
        </div>
        <div className="grow" />
        <button type="button" className="btn" title="Look up which aliases match a certain IP address" onClick={() => setFinding(true)}>
          <Search size={15} /> Find references
        </button>
      </section>
      {current ? (
        <BootGrid
          key={current}
          api={{ search: `/api/firewall/alias_util/list/${encodeURIComponent(current)}` }}
          readOnly
          reloadKey={version}
          rowCount={50}
          columns={[
            { id: "ip", label: "IP Address" },
            { id: "in_block_p", label: "packets in (block)", visible: false },
            { id: "in_block_b", label: "bytes in (block)", visible: false },
            { id: "in_pass_p", label: "packets in (pass)" },
            { id: "in_pass_b", label: "bytes in (pass)" },
            { id: "out_block_p", label: "packets out (block)", visible: false },
            { id: "out_block_b", label: "bytes out (block)", visible: false },
            { id: "out_pass_p", label: "packets out (pass)" },
            { id: "out_pass_b", label: "bytes out (pass)" },
          ]}
          commands={[
            {
              title: "Delete",
              icon: Trash2,
              danger: true,
              onClick: async (row, { reload }) => {
                await postJson(`/api/firewall/alias_util/delete/${encodeURIComponent(current)}`, { address: row.ip });
                reload();
              },
            },
          ]}
        />
      ) : null}
      {finding ? <FindReferences onClose={() => setFinding(false)} onPick={(alias) => { setTable(alias); setFinding(false); }} /> : null}
    </>
  );
}

export const pages = {
  "/ui/firewall/alias": { feature: null, parts: [{ type: "fwAliases" }] },
  "/ui/firewall/alias_util/": { feature: null, parts: [{ type: "fwAliasUtil" }] },
};

export const parts = {
  fwAliases: FirewallAliases,
  fwAliasUtil: FirewallAliasUtil,
};
