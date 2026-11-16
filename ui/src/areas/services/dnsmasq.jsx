// Services: Dnsmasq DNS & DHCP (views/OPNsense/Dnsmasq/settings.volt, leases.volt).
import { useEffect, useMemo, useRef, useState, useTransition } from "react";
import { Filter, Plus, Search, Table, Upload } from "lucide-react";
import { getJson, postJson, session } from "../../lib/api.js";
import { Modal, useToast } from "../../components/ui.jsx";
import { ApplyButton, MultiSelect, MvcForm, MvcGrid, RecordGrid, ServiceBar, col, hideByStyle, message } from "./kit.jsx";
import { go, routeParts, urlHash, urlPreset } from "../../lib/router.js";

const S = "/api/dnsmasq/settings";
const APPLY = "/api/dnsmasq/service/reconfigure";

const crud = (noun) => ({
  search: `${S}/search_${noun}`,
  get: `${S}/get_${noun}`,
  set: `${S}/set_${noun}`,
  add: `${S}/add_${noun}`,
  del: `${S}/del_${noun}`,
});

function ApplyBar({ onDone }) {
  return (
    <div className="panel savebar">
      <span>Apply the saved settings to dnsmasq.</span>
      <div className="grow" />
      <ApplyButton url={APPLY} onDone={onDone} />
    </div>
  );
}

/** `$('#tag_select').fetch_options('/api/dnsmasq/settings/get_tag_list')`: [value, label, group] rows. */
async function tagOptions() {
  const data = await getJson(`${S}/get_tag_list`).catch(() => null);
  const list = [];
  for (const group of Object.values(data ?? {})) for (const item of group.items ?? []) list.push([item.value, item.label, group.label]);
  return list;
}

function TagFilter({ options, value, onChange }) {
  return (
    <>
      <button type="button" className="icon" title="Clear Selection" aria-label="Clear tag selection" onClick={() => onChange([])}>
        <Filter size={15} className={value.length ? "yes" : ""} />
      </button>
      <MultiSelect label="Tags & Interfaces" options={options} value={value} onChange={onChange} />
    </>
  );
}

/**
 * settings.volt is one page: the general form, the tag list and the service status load
 * with it whichever tab is open; a grid loads when its tab is shown.
 */
export function DnsmasqPage({ tab }) {
  const [tick, setTick] = useState(0);
  const [tags, setTags] = useState([]);
  useEffect(() => {
    tagOptions().then(setTags);
  }, []);
  return (
    <>
      <ServiceBar module="dnsmasq" refreshKey={tick} />
      <div className="services-pane" hidden={tab !== "general"}>
        <MvcForm title="General" get={`${S}/get`} set={`${S}/set`} root="dnsmasq" form="Dnsmasq/general" apply={APPLY} mode="apply" onSaved={(_, applied) => applied && setTick((v) => v + 1)} />
      </div>
      {SPECS[tab] ? <DnsmasqGrid tab={tab} tagOptions={tags} /> : null}
    </>
  );
}

const SPECS = {
  domains: { noun: "domain", record: "domainoverride", form: "Dnsmasq/dialogDomainOverride", title: "Edit Domain Override", tags: false },
  hosts: { noun: "host", record: "host", form: "Dnsmasq/dialogHostOverride", title: "Edit Host Override", tags: true, presetKeys: ["set_tag"] },
  dhcpranges: { noun: "range", record: "range", form: "Dnsmasq/dialogDHCPrange", title: "Edit DHCP range", tags: true, grouped: true, presetKeys: ["interface", "set_tag"] },
  dhcpoptions: { noun: "option", record: "option", form: "Dnsmasq/dialogDHCPoption", title: "Edit DHCP option", tags: true, grouped: true, presetKeys: ["interface", "tag"] },
  dhcpboot: { noun: "boot", record: "boot", form: "Dnsmasq/dialogDHCPboot", title: "Edit DHCP boot", tags: true, grouped: true, presetKeys: ["interface", "tag"] },
  dhcptags: { noun: "tag", record: "tag", form: "Dnsmasq/dialogDHCPtag", title: "Edit DHCP tag", tags: true },
};

function UploadHosts({ onDone }) {
  const toast = useToast();
  const [open, setOpen] = useState(false);
  const [busy, start] = useTransition();
  const file = useRef(null);
  return (
    <>
      <button type="button" className="icon" title="Import csv" aria-label="Import csv" onClick={() => setOpen(true)}>
        <Upload size={15} />
      </button>
      {open ? (
        <Modal
          title="Import hosts"
          onClose={() => setOpen(false)}
          footer={
            <>
              <div className="grow" />
              <button
                type="button"
                className="btn primary"
                disabled={busy}
                onClick={() =>
                  start(async () => {
                    const payload = await file.current?.files?.[0]?.text();
                    if (!payload) return;
                    const data = await postJson(`${S}/upload_hosts`, { payload });
                    if (data?.validations?.length) toast(data.validations.map((item) => `${item.sequence}: ${item.field} ${item.message}`).join(" "), "bad");
                    else toast(`Imported: ${data?.inserted ?? 0} new, ${data?.updated ?? 0} updated.`);
                    setOpen(false);
                    onDone();
                  })
                }
              >
                Import
              </button>
            </>
          }
        >
          <input type="file" accept=".csv,text/csv,text/plain" ref={file} aria-label="CSV file" />
        </Modal>
      ) : null}
    </>
  );
}

async function downloadHosts() {
  const response = await fetch(`${S}/download_hosts`, { headers: { authorization: `Bearer ${session.token()}` } });
  const blob = await response.blob();
  const link = document.createElement("a");
  link.href = URL.createObjectURL(blob);
  link.download = "hosts.csv";
  link.click();
  URL.revokeObjectURL(link.href);
}

function DnsmasqGrid({ tab, tagOptions: options }) {
  const spec = SPECS[tab];
  const [tags, setTags] = useState([]);
  const [tick, setTick] = useState(0);
  // settings.volt: every grid gets triggerEditFor: getUrlHash('edit') and initialSearchPhrase:
  // getUrlHash('search'); "#hosts?host=…&ip=…&hwaddr=…&client_id=…" opens Add with those values.
  const [incoming] = useState(() => {
    const preset = tab === "hosts" && routeParts().fragment.startsWith("hosts?") ? urlPreset() : null;
    if (preset) window.history.replaceState(null, "", `#${routeParts().route.split("!")[0]}!hosts`);
    return { search: urlHash("search") || "", edit: urlHash("edit") || "", add: preset };
  });
  const hide = useMemo(
    () =>
      hideByStyle(spec.form, (values) => {
        const addr = values.start_addr ?? "";
        return {
          style_dhcpv4: !addr.includes(":"),
          style_dhcpv6: addr.includes(":"),
          style_ra: String(values.ra_mode ?? "").trim() !== "",
          style_set: values.type === "set",
          style_match: values.type === "match",
        };
      }),
    [spec.form],
  );
  const preset = tags.length && spec.presetKeys ? Object.fromEntries(spec.presetKeys.map((key) => [key, tags.join(",")])) : undefined;
  const toolbar = (
    <>
      {spec.tags ? <TagFilter options={options} value={tags} onChange={setTags} /> : null}
      {tab === "hosts" ? (
        <>
          <UploadHosts onDone={() => setTick((v) => v + 1)} />
          <button type="button" className="icon" title="Export as csv" aria-label="Export as csv" onClick={downloadHosts}>
            <Table size={15} />
          </button>
        </>
      ) : null}
    </>
  );
  return (
    <>
      <MvcGrid
        key={tab}
        api={crud(spec.noun)}
        record={spec.record}
        form={spec.form}
        noun={spec.noun}
        dialogTitle={spec.title}
        apply={APPLY}
        params={tags.length ? { tags } : undefined}
        toolbar={toolbar}
        hide={hide}
        reloadKey={tick}
        groupBy={spec.grouped ? { id: "interface", empty: "Any" } : undefined}
        initialSort={spec.grouped ? { id: "interface", dir: "asc" } : undefined}
        initialSearch={incoming.search}
        openOnMount={incoming.add ? { uuid: null, preset: incoming.add } : incoming.edit ? { uuid: incoming.edit } : undefined}
        addPreset={preset}
      />
      <ApplyBar />
    </>
  );
}


function formatTime(value) {
  if (!value) return "";
  const date = new Date(Number(value) * 1000);
  const pad = (n) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

export function DnsmasqLeases() {
  // leases.volt: initialSearchPhrase: getUrlHash('search').
  const [initialSearch] = useState(() => urlHash("search") || "");
  const [interfaces, setInterfaces] = useState([]);
  const [known, setKnown] = useState({});
  const [protocol, setProtocol] = useState("");
  const columns = [
    col("if_descr", "Interface"),
    col("address", "IP Address"),
    col("hwaddr", "MAC Address", { render: (row) => <>{row.hwaddr}{row.mac_info ? <><br /><small><i>{row.mac_info}</i></small></> : null}</> }),
    col("iaid", "IAID"),
    col("client_id", "DUID"),
    col("expire", "Expire", { render: (row) => formatTime(row.expire) }),
    col("hostname", "Hostname"),
    col("is_reserved", "Lease Type", { render: (row) => (row.is_reserved?.length ? "static" : "dynamic") }),
  ];
  const goto = (row) => {
    const reserved = row.is_reserved ?? [];
    if (reserved.length) {
      go(`/ui/dnsmasq/settings#hosts&search=${encodeURIComponent(reserved.includes("client_id") && row.client_id ? row.client_id : row.hwaddr)}`);
    } else {
      const add = { ip: row.address || "" };
      if (row.client_id?.includes(":")) add.client_id = row.client_id;
      if (row.hwaddr) add.hwaddr = row.hwaddr;
      if (row.hostname && !row.hostname.includes("*")) add.host = row.hostname;
      go(`/ui/dnsmasq/settings#hosts?${new URLSearchParams(add)}`);
    }
  };
  return (
    <>
      <ServiceBar module="dnsmasq" />
      <RecordGrid
        url="/api/dnsmasq/leases/search"
        initialSearch={initialSearch}
        columns={columns}
        params={{ selected_interfaces: interfaces, selected_protocol: protocol }}
        initialSort={{ id: "address", dir: "asc" }}
        onData={(data) => data?.interfaces && setKnown((current) => ({ ...current, ...data.interfaces }))}
        toolbar={
          <>
            <MultiSelect label="All Interfaces" options={Object.entries(known)} value={interfaces} onChange={setInterfaces} />
            <select aria-label="Protocol" value={protocol} onChange={(event) => setProtocol(event.target.value)}>
              <option value="">IPv4/IPv6</option>
              <option value="ipv4">IPv4</option>
              <option value="ipv6">IPv6</option>
            </select>
          </>
        }
        rowActions={(row) =>
          row.is_reserved?.length ? (
            <button type="button" className="icon" title="Find Reservation" aria-label="Find Reservation" onClick={() => goto(row)}>
              <Search size={15} />
            </button>
          ) : (
            <button type="button" className="icon" title="Add Reservation" aria-label="Add Reservation" onClick={() => goto(row)}>
              <Plus size={15} />
            </button>
          )
        }
      />
    </>
  );
}
