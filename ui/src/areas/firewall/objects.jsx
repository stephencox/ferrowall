// Firewall: Categories and Firewall: Groups (category.volt, group.volt).
import { useState } from "react";
import { BootGrid, CsvButtons, DirtyBanner, ApplyButton, Tabs } from "./kit.jsx";

const categoryApi = {
  search: "/api/firewall/category/search_item",
  get: "/api/firewall/category/get_item",
  set: "/api/firewall/category/set_item",
  add: "/api/firewall/category/add_item",
  del: "/api/firewall/category/del_item",
};

function ColorInput({ state, onChange }) {
  const value = state?.value ?? "";
  return (
    <div className="fw-toolbar">
      <input type="color" className="fw-color" value={`#${/^[0-9a-fA-F]{6}$/.test(value) ? value : "000000"}`} onChange={(event) => onChange(event.target.value.slice(1))} aria-label="Color" />
      <input value={value} onChange={(event) => onChange(event.target.value.replace(/^#/, ""))} spellCheck={false} placeholder="rrggbb" style={{ maxWidth: 120 }} />
    </div>
  );
}

export function FirewallCategories() {
  const [tab, setTab] = useState("grid-categories");
  const [reloadKey, setReloadKey] = useState(0);
  return (
    <>
      <Tabs tabs={[{ id: "grid-categories", label: "Categories" }]} active={tab} onChange={setTab} />
      <BootGrid
        api={categoryApi}
        recordKey="category"
        form="Firewall/categoryEdit"
        dialogTitle="Edit category"
        reloadKey={reloadKey}
        footer={<CsvButtons download="/api/firewall/category/download" upload="/api/firewall/category/upload" onImported={() => setReloadKey((k) => k + 1)} />}
        formatters={{
          color: (value) => (value ? <i className="fw-dot" style={{ background: `#${value}` }} aria-label={`#${value}`} /> : null),
        }}
        renderField={(field, state, onChange) => (field.id === "category.color" ? <ColorInput state={state} onChange={onChange} /> : undefined)}
      />
    </>
  );
}

const groupApi = {
  search: "/api/firewall/group/search_item",
  get: "/api/firewall/group/get_item",
  set: "/api/firewall/group/set_item",
  add: "/api/firewall/group/add_item",
  del: "/api/firewall/group/del_item",
};

/** Interface the Rules page should open on (PHP's `#interface=` hash). */
export function rememberInterface(name) {
  try {
    sessionStorage.setItem("opn-fw-interface", name);
  } catch {
    // storage blocked: the rules page opens on its default selection
  }
}

export function FirewallGroups() {
  const [dirty, setDirty] = useState(false);
  // Internal groups (enc0, openvpn, wireguard) carry no uuid and get no commands.
  const internal = (row) => !String(row.uuid).includes("-");
  return (
    <>
      {dirty ? <DirtyBanner url="/api/firewall/group/reconfigure" onDone={() => setDirty(false)} /> : null}
      <BootGrid
        api={groupApi}
        recordKey="group"
        form="Firewall/groupEdit"
        dialogTitle="Edit Group"
        onChanged={() => setDirty(true)}
        rowClass={(row) => (internal(row) ? "fw-internal" : "")}
        noCommands={internal}
        formatters={{
          // PHP links to /ui/firewall/filter/#interface=<name>; the rules page reads this hint.
          ifname: (value) => (
            <a href="#/ui/firewall/filter" onClick={() => rememberInterface(value)}>
              {value}
            </a>
          ),
        }}
      />
      <section className="panel fw-section">
        <ApplyButton url="/api/firewall/group/reconfigure" dirty={dirty} onDone={() => setDirty(false)} />
      </section>
    </>
  );
}

export const pages = {
  "/ui/firewall/category": { feature: null, parts: [{ type: "fwCategories" }] },
  "/ui/firewall/group": { feature: null, parts: [{ type: "fwGroups" }] },
};

export const parts = {
  fwCategories: FirewallCategories,
  fwGroups: FirewallGroups,
};
