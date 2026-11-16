// Services: Kea DHCP (views/OPNsense/Kea/*.volt).
import { useEffect, useMemo, useState, useTransition } from "react";
import { Plus, Search, Table, Trash2, Upload } from "lucide-react";
import { getJson, postJson, session } from "../../lib/api.js";
import { Modal, useToast } from "../../components/ui.jsx";
import { ApplyButton, MultiSelect, MvcForm, MvcGrid, RecordGrid, ServiceBar, Tabs, col, formFields, hideByStyle, message, useConfirm } from "./kit.jsx";
import { go, routeParts, urlHash, urlPreset, urlTab } from "../../lib/router.js";

const APPLY = "/api/kea/service/reconfigure";

function ApplyBar({ onDone }) {
  return (
    <div className="panel savebar">
      <span>Apply the saved settings to Kea.</span>
      <div className="grow" />
      <ApplyButton url={APPLY} onDone={onDone} />
    </div>
  );
}

/** `manual_config`: only the section holding that checkbox stays visible. */
function manualHide(form, flag) {
  const fields = formFields(form);
  return (values) => {
    if (values[flag] !== "1") return [];
    let section = 0;
    let own = -1;
    const sections = fields.map((field) => {
      if (field.header !== undefined) section += 1;
      if (field.path === flag) own = section;
      return section;
    });
    return fields.filter((field, index) => field.path && sections[index] !== own).map((field) => field.path);
  };
}

export function KeaDdns() {
  const [tick, setTick] = useState(0);
  return (
    <>
      <ServiceBar module="kea" refreshKey={tick} />
      <MvcForm get="/api/kea/ddns/get" set="/api/kea/ddns/set" root="ddns" form="Kea/ddnsSettings" apply={APPLY} mode="apply" hide={manualHide("Kea/ddnsSettings", "general.manual_config")} onSaved={(_, applied) => applied && setTick((v) => v + 1)} />
    </>
  );
}

/** Services: Kea DHCP: Control Agent (ctrl_agent.volt): agentSettings form, Kea apply. */
export function KeaCtrlAgent() {
  const [tick, setTick] = useState(0);
  return (
    <>
      <ServiceBar module="kea" refreshKey={tick} />
      <MvcForm get="/api/kea/ctrl_agent/get" set="/api/kea/ctrl_agent/set" root="ctrlagent" form="Kea/agentSettings" apply={APPLY} mode="apply" onSaved={(_, applied) => applied && setTick((v) => v + 1)} />
    </>
  );
}

const crud = (family, noun) => ({
  search: `/api/kea/${family}/search_${noun}`,
  get: `/api/kea/${family}/get_${noun}`,
  set: `/api/kea/${family}/set_${noun}`,
  add: `/api/kea/${family}/add_${noun}`,
  del: `/api/kea/${family}/del_${noun}`,
});

function UploadCsv({ url, title, onDone }) {
  const toast = useToast();
  const [open, setOpen] = useState(false);
  const [busy, start] = useTransition();
  const [file, setFile] = useState(null);
  return (
    <>
      <button type="button" className="icon" title="Import csv" aria-label="Import csv" onClick={() => setOpen(true)}>
        <Upload size={15} />
      </button>
      {open ? (
        <Modal
          title={title}
          onClose={() => setOpen(false)}
          footer={
            <>
              <div className="grow" />
              <button
                type="button"
                className="btn primary"
                disabled={busy || !file}
                onClick={() =>
                  start(async () => {
                    const data = await postJson(url, { payload: await file.text() });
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
          <input type="file" accept=".csv,text/csv,text/plain" aria-label="CSV file" onChange={(event) => setFile(event.target.files?.[0] ?? null)} />
        </Modal>
      ) : null}
    </>
  );
}

async function download(url, name) {
  const response = await fetch(url, { headers: { authorization: `Bearer ${session.token()}` } });
  const blob = await response.blob();
  const link = document.createElement("a");
  link.href = URL.createObjectURL(blob);
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}

function Dhcp({ v }) {
  const family = `dhcpv${v}`;
  const [tick, setTick] = useState(0);
  const [manual, setManual] = useState(false);
  // dhcpv4/v6.volt: the fragment picks the tab ("#reservations&search=…", default #settings),
  // grids get triggerEditFor/initialSearchPhrase from it, "#reservations?ip_address=…" opens Add.
  const [incoming, setIncoming] = useState(() => {
    const preset = routeParts().fragment.startsWith("reservations?") ? urlPreset() : null;
    if (preset) window.history.replaceState(null, "", `#${routeParts().route.split("!")[0]}!reservations`);
    const tab = preset ? "reservations" : urlTab(["settings", "subnets", "pdpools", "reservations", "options", "ha-peers"], "settings");
    return { tab, search: urlHash("search") || "", edit: urlHash("edit") || "", add: preset };
  });
  // dhcpv4/v6.volt maps /get into the settings form on load whatever tab is open, so
  // general.manual_config hides the other tabs even on a #reservations link. The
  // settings form does that load itself when it is the tab opened.
  const [formOpensFirst] = useState(() => incoming.tab === "settings");
  useEffect(() => {
    if (formOpensFirst) return;
    getJson(`/api/kea/${family}/get`)
      .then((data) => setManual(data?.[family]?.general?.manual_config === "1"))
      .catch(() => {});
  }, [family, formOpensFirst]);
  // Only the grid of the tab the link opened sees its #search=/#edit= (the others are built
  // after a tab click has replaced the fragment).
  const linked = (id) => (incoming.tab !== id ? {} : {
    initialSearch: incoming.search,
    openOnMount: incoming.add ? { uuid: null, preset: incoming.add } : incoming.edit ? { uuid: incoming.edit } : undefined,
  });
  const subnetHide = useMemo(() => hideByStyle(`Kea/dialogSubnet${v}`, (values) => ({ option_data_autocollect: values.option_data_autocollect !== "1" })), [v]);
  const reservations = (
    <MvcGrid
      api={crud(family, "reservation")}
      record="reservation"
      form={`Kea/dialogReservation${v}`}
      noun="reservation"
      dialogTitle="Edit Reservation"
      apply={APPLY}
      reloadKey={tick}
      groupBy={v === 4 ? { id: "subnet", empty: "" } : undefined}
      {...linked("reservations")}
      toolbar={
        <>
          <UploadCsv url={`/api/kea/${family}/upload_reservations`} title="Import Reservations" onDone={() => setTick((t) => t + 1)} />
          <button type="button" className="icon" title="Export as csv" aria-label="Export as csv" onClick={() => download(`/api/kea/${family}/download_reservations`, "reservations.csv")}>
            <Table size={15} />
          </button>
        </>
      }
    />
  );
  const tabs = [
    {
      id: "settings",
      label: "Settings",
      render: () => (
        <MvcForm
          get={`/api/kea/${family}/get`}
          set={`/api/kea/${family}/set`}
          root={family}
          form={`Kea/generalSettings${v}`}
          apply={APPLY}
          mode="apply"
          hide={manualHide(`Kea/generalSettings${v}`, "general.manual_config")}
          onLoaded={(values) => setManual(values["general.manual_config"] === "1")}
          onSaved={(values) => setManual(values["general.manual_config"] === "1")}
        />
      ),
    },
    { id: "subnets", label: "Subnets", render: () => <MvcGrid api={crud(family, "subnet")} record={`subnet${v}`} {...linked("subnets")} form={`Kea/dialogSubnet${v}`} noun="subnet" dialogTitle="Edit Subnet" apply={APPLY} hide={subnetHide} /> },
    ...(v === 6 ? [{ id: "pdpools", label: "PD Pools", render: () => <MvcGrid api={crud(family, "pd_pool")} record="pd_pool" {...linked("pdpools")} form="Kea/dialogPDPool6" noun="PD pool" dialogTitle="Edit PD Pool" apply={APPLY} /> }] : []),
    { id: "reservations", label: "Reservations", render: () => reservations },
    { id: "options", label: "Options", render: () => <MvcGrid api={crud(family, "option")} record="option" {...linked("options")} form={`Kea/dialogOption${v}`} noun="option" dialogTitle="Edit Option" apply={APPLY} /> },
    { id: "ha-peers", label: "HA Peers", render: () => <MvcGrid api={crud(family, "peer")} record="peer" {...linked("ha-peers")} form={`Kea/dialogPeer${v}`} noun="peer" dialogTitle="Edit Peer" apply={APPLY} /> },
  ].filter((tab) => !manual || tab.id === "settings");
  return (
    <>
      <ServiceBar module="kea" refreshKey={tick} />
      <Tabs tabs={tabs} hashTabs initial={incoming.tab} onPick={() => setIncoming((now) => ({ ...now, tab: null }))} />
      <ApplyBar onDone={() => setTick((t) => t + 1)} />
    </>
  );
}

export const KeaV4 = () => <Dhcp v={4} />;
export const KeaV6 = () => <Dhcp v={6} />;

const STATES = { 0: "assigned", 1: "declined", 2: "expired reclaimed", 3: "released", 4: "registered" };

function formatTime(value) {
  if (!value) return "";
  const date = new Date(Number(value) * 1000);
  const pad = (n) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

function Leases({ v }) {
  // leases4/6.volt: initialSearchPhrase: getUrlHash('search').
  const [initialSearch] = useState(() => urlHash("search") || "");
  const toast = useToast();
  const [ask, confirmNode] = useConfirm();
  const [interfaces, setInterfaces] = useState([]);
  const [known, setKnown] = useState({});
  const [tick, setTick] = useState(0);
  const mac = (row) => <>{row.hwaddr}{row.mac_info ? <><br /><small><i>{row.mac_info}</i></small></> : null}</>;
  const columns = [
    col("if_descr", "Interface"),
    col("address", "IP Address"),
    ...(v === 6
      ? [col("prefix_len", "Length"), col("type", "Type"), col("duid", "DUID"), col("iaid", "IAID"), col("hwaddr", "MAC Address", { render: mac }), col("valid_lifetime", "Lifetime")]
      : [col("hwaddr", "MAC Address", { render: mac }), col("client_id", "Client ID"), col("valid_lifetime", "Lifetime")]),
    col("expire", "Expire", { render: (row) => formatTime(row.expire) }),
    col("hostname", "Hostname"),
    col("state", "State", { render: (row) => STATES[row.state] ?? row.state }),
    col("is_reserved", "Lease Type", { render: (row) => (row.is_reserved?.length ? "static" : "dynamic") }),
  ];
  const reserve = (row) => {
    const reserved = row.is_reserved ?? [];
    const base = `/ui/kea/dhcp/v${v}#reservations`;
    if (reserved.length) {
      const search = v === 6 ? (reserved.includes("duid") ? row.duid : row.hwaddr) : reserved.includes("client_id") ? row.client_id : row.hwaddr;
      go(`${base}&search=${encodeURIComponent(search || "")}`);
    } else if (v === 6) {
      const prefix = row.type === "IA_PD";
      go(`${base}?${new URLSearchParams({ ip_address: prefix ? "" : row.address || "", prefix: prefix ? `${row.address}/${parseInt(row.prefix_len, 10)}` : "", duid: row.duid || "", hostname: row.hostname || "" })}`);
    } else {
      go(`${base}?${new URLSearchParams({ ip_address: row.address || "", hw_address: row.hwaddr || "", client_id: row.client_id || "", hostname: row.hostname || "" })}`);
    }
  };
  const remove = (row) =>
    ask({
      title: "Delete Lease",
      text: `Delete the lease for ${row.address}?`,
      onYes: async () => {
        const data = await postJson(`/api/kea/leases${v}/del_lease/${encodeURIComponent(row.address)}`);
        if (data?.status !== "ok") toast(message(data, "The lease was not deleted."), "bad");
        setTick((t) => t + 1);
      },
    });
  return (
    <>
      <ServiceBar module="kea" />
      <RecordGrid
        initialSearch={initialSearch}
        url={`/api/kea/leases${v}/search`}
        columns={columns}
        params={{ selected_interfaces: interfaces }}
        reloadKey={tick}
        initialSort={{ id: "address", dir: "asc" }}
        onData={(data) => data?.interfaces && !Array.isArray(data.interfaces) && setKnown((current) => ({ ...current, ...data.interfaces }))}
        toolbar={<MultiSelect label="All Interfaces" options={Object.entries(known)} value={interfaces} onChange={setInterfaces} />}
        rowActions={(row) => (
          <>
            <button type="button" className="icon" title={row.is_reserved?.length ? "Find Reservation" : "Add Reservation"} aria-label={row.is_reserved?.length ? "Find Reservation" : "Add Reservation"} onClick={() => reserve(row)}>
              {row.is_reserved?.length ? <Search size={15} /> : <Plus size={15} />}
            </button>
            <button type="button" className="icon danger" title="Delete Lease" aria-label="Delete Lease" onClick={() => remove(row)}>
              <Trash2 size={15} />
            </button>
          </>
        )}
      />
      {confirmNode}
    </>
  );
}

export const KeaLeases4 = () => <Leases v={4} />;
export const KeaLeases6 = () => <Leases v={6} />;
