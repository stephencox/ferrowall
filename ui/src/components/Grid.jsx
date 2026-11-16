import { Suspense, use, useDeferredValue, useEffect, useMemo, useOptimistic, useState, useTransition } from "react";
import {
  ArrowDown, ArrowUp, ArrowUpDown, Check, ChevronLeft, ChevronRight, CopyPlus, KeyRound, LoaderCircle, Pencil,
  Plus, Search, Trash2,
} from "lucide-react";
import { Field, fromOptionDict, isBoolean, isOptionDict, localCheck } from "./Field.jsx";
import { ApplyBanner, ApplyNow, Modal, Skeleton, Switch, useToast } from "./ui.jsx";
import { failure, getJson, invalidate, postJson, saved, useRead } from "../lib/api.js";
import { humanize, matchDialogForm } from "../lib/meta.js";
import { useView } from "../lib/view.js";

const verb = (add, name) => add?.replace(/\/add(_?)([^/]*)$/, `/${name}$1$2`);

function endpoints(spec) {
  return {
    search: spec.search,
    add: spec.add,
    del: spec.del,
    get: spec.get ?? verb(spec.add, "get"),
    set: spec.set ?? verb(spec.add, "set"),
    toggle: spec.toggle ?? verb(spec.add, "toggle"),
  };
}

// Columns that hold addresses, ports, keys or commands read better in mono.
const monoKey = /(^|[_-])(address|addr|net|ip|ipaddr|mac|port|key|pubkey|tunable|command|server|gateway|subnet|if|vlanif)([_-]|$)/i;

const enabledKey = (row) => ["enabled", "enable"].find((key) => key in row && ["0", "1"].includes(row[key]));

export function Grid({ spec }) {
  const [version, setVersion] = useState(0);
  const promise = useRead(`${spec.search}#${version}`, "POST");
  return (
    <section className="panel grid">
      <Suspense fallback={<Skeleton rows={5} />}>
        <GridBody spec={spec} promise={promise} reload={() => {
          invalidate(spec.search);
          setVersion((v) => v + 1);
        }} />
      </Suspense>
    </section>
  );
}

function GridBody({ spec, promise, reload }) {
  // The #version suffix only busts the cache; fetch never sends a fragment.
  const data = use(promise);
  const api = endpoints(spec);
  const toast = useToast();
  const view = useView();
  const rows = Array.isArray(data?.rows) ? data.rows : [];
  const [query, setQuery] = useState("");
  const deferred = useDeferredValue(query);
  const [sort, setSort] = useState(null);
  // opnsense_bootgrid.js: 50 rows a page, then 100, 200, 500, 1000 and All.
  const [size, setSize] = useState(50);
  const [page, setPage] = useState(0);
  const [picked, setPicked] = useState(() => new Set());
  const [editing, setEditing] = useState(null);
  const [needsApply, setNeedsApply] = useState(false);
  const [busy, start] = useTransition();

  const sampleKeys = Object.keys(rows[0] ?? spec.blank ?? {});
  const dialog = useMemo(
    () => matchDialogForm(spec.recordKey, [...sampleKeys, ...Object.keys(spec.blank ?? {})], spec.search),
    [spec.recordKey, spec.search, sampleKeys.join()],
  );
  const fieldOf = (key) => dialog?.fields.find((field) => field.id && field.id.split(".").slice(1).join(".") === key);

  const toggleKey = rows[0]
    ? enabledKey(rows[0])
    : dialog?.fields.find((field) => field.grid?.formatter === "rowtoggle")?.id.split(".").slice(1).join(".");
  const columns = useMemo(() => {
    let keys;
    const grid = dialog?.fields.filter((field) => field.grid?.visible);
    const gridKeys = grid?.map((field) => field.id.split(".").slice(1).join(".")).filter((key) => key !== toggleKey) ?? [];
    if (gridKeys.length >= 2) {
      keys = grid.sort((a, b) => (a.grid.sequence ?? 1000) - (b.grid.sequence ?? 1000)).map((field) => field.id.split(".").slice(1).join("."));
    } else {
      keys = spec.columns?.length ? spec.columns : sampleKeys.filter((key) => key !== "uuid").slice(0, 5);
    }
    keys = keys.filter((key) => key !== toggleKey && (!rows.length || key in rows[0]));
    // Like bootgrid's column picker defaults: skip columns no row fills in.
    if (rows.length && keys.length > 4) {
      const filled = keys.filter((key) => rows.some((row) => row[key] !== "" && row[key] != null));
      if (filled.length >= 3) keys = filled;
    }
    return keys.slice(0, 9);
  }, [dialog, spec.columns, toggleKey, rows]);

  const [optimistic, setOptimistic] = useOptimistic(rows, (current, { uuid, key, value }) =>
    current.map((row) => (row.uuid === uuid ? { ...row, [key]: value } : row)),
  );

  const display = (key, value) => {
    const field = fieldOf(key);
    if (value == null) return "";
    if (typeof value === "object") return Array.isArray(value) ? value.join(", ") : "";
    if (value === "" && ["any", "alias"].includes(field?.grid?.formatter)) return "any";
    if (field?.options) {
      return String(value)
        .split(",")
        .map((item) => field.options.find((option) => (Array.isArray(option) ? option[0] : option.key) === item)?.[1] ?? item)
        .join(", ");
    }
    return String(value);
  };

  const filtered = useMemo(() => {
    const needle = deferred.trim().toLowerCase();
    let list = needle
      ? optimistic.filter((row) => Object.values(row).some((value) => String(value ?? "").toLowerCase().includes(needle)))
      : optimistic;
    if (sort) {
      list = [...list].sort((a, b) => {
        const left = display(sort.key, a[sort.key]);
        const right = display(sort.key, b[sort.key]);
        return left.localeCompare(right, undefined, { numeric: true }) * (sort.dir === "asc" ? 1 : -1);
      });
    }
    return list;
  }, [optimistic, deferred, sort]);

  const pages = size ? Math.max(1, Math.ceil(filtered.length / size)) : 1;
  const shown = size ? filtered.slice(page * size, page * size + size) : filtered;
  const stale = query !== deferred;

  function toggle(row) {
    const next = row[toggleKey] === "1" ? "0" : "1";
    start(async () => {
      setOptimistic({ uuid: row.uuid, key: toggleKey, value: next });
      const response = await postJson(`${api.toggle}/${row.uuid}`);
      if (response?.errorMessage || response?.result === "failed") {
        toast(failure(response, "Toggle failed."), "bad");
      } else if (spec.apply) setNeedsApply(true);
      reload();
    });
  }

  function remove(uuids) {
    if (!window.confirm(uuids.length === 1 ? `Delete this ${spec.noun}?` : `Delete ${uuids.length} ${spec.noun} entries?`)) return;
    start(async () => {
      for (const uuid of uuids) {
        const response = await postJson(`${api.del}/${uuid}`);
        if (response?.result !== "deleted") {
          toast(failure(response, `This ${spec.noun} was not deleted.`), "bad");
          break;
        }
      }
      setPicked(new Set());
      if (spec.apply) setNeedsApply(true);
      reload();
    });
  }

  const sortBy = (key) =>
    setSort((current) => (current?.key !== key ? { key, dir: "asc" } : current.dir === "asc" ? { key, dir: "desc" } : null));

  const title = humanize(spec.noun);
  const allPicked = shown.length > 0 && shown.every((row) => picked.has(row.uuid));

  if (data?.errorMessage) {
    return (
      <div className="notice bad">
        <strong>{title} could not be listed.</strong>
        <p>{data.errorMessage}</p>
      </div>
    );
  }

  return (
    <>
      <header className="panel-head">
        <h2>{title.endsWith("s") ? title : `${title}s`}</h2>
        {dialog ? <span className="tag quiet" title="Columns, labels and the edit dialog come from this OPNsense form definition.">{dialog.name}.xml</span> : null}
        <div className="grow" />
        <label className="search-box">
          <Search size={15} />
          <input value={query} placeholder="Search" aria-label={`Search ${spec.noun}`} onChange={(event) => { setQuery(event.target.value); setPage(0); }} />
        </label>
      </header>
      {needsApply && spec.apply ? <ApplyBanner url={spec.apply} onDone={() => setNeedsApply(false)} /> : null}
      <div className={stale || busy ? "table-wrap stale" : "table-wrap"}>
        <table>
          <thead>
            <tr>
              <th className="pick">
                <input type="checkbox" aria-label="Select all" checked={allPicked} onChange={() => setPicked(allPicked ? new Set() : new Set(shown.map((row) => row.uuid)))} />
              </th>
              {toggleKey ? <th className="narrow">Enabled</th> : null}
              {columns.map((key) => (
                <th key={key} aria-sort={sort?.key === key ? (sort.dir === "asc" ? "ascending" : "descending") : "none"}>
                  <button type="button" className="sort" onClick={() => sortBy(key)}>
                    {fieldOf(key)?.label || humanize(key)}
                    {sort?.key === key ? sort.dir === "asc" ? <ArrowUp size={13} /> : <ArrowDown size={13} /> : <ArrowUpDown size={13} className="faint" />}
                  </button>
                </th>
              ))}
              <th className="actions">Commands</th>
            </tr>
          </thead>
          <tbody>
            {shown.map((row) => (
              <tr key={row.uuid} className={toggleKey && row[toggleKey] !== "1" ? "off" : ""}>
                <td className="pick">
                  <input
                    type="checkbox"
                    aria-label="Select row"
                    checked={picked.has(row.uuid)}
                    onChange={() => setPicked((current) => {
                      const next = new Set(current);
                      next.has(row.uuid) ? next.delete(row.uuid) : next.add(row.uuid);
                      return next;
                    })}
                  />
                </td>
                {toggleKey ? (
                  <td className="narrow">
                    <Switch checked={row[toggleKey] === "1"} label="Enabled" onChange={() => toggle(row)} />
                  </td>
                ) : null}
                {columns.map((key) => {
                  const field = fieldOf(key);
                  const value = row[key];
                  return (
                    <td key={key} className={monoKey.test(key) ? "mono" : ""}>
                      {field && isBoolean(field) && ["0", "1"].includes(value) ? (value === "1" ? <Check size={15} className="yes" aria-label="yes" /> : <span className="faint">—</span>) : display(key, value)}
                    </td>
                  );
                })}
                <td className="actions">
                  {spec.add ? (
                    <>
                      <button type="button" className="icon" aria-label="Edit" title="Edit" onClick={() => setEditing({ uuid: row.uuid, row })}>
                        <Pencil size={15} />
                      </button>
                      <button type="button" className="icon" aria-label="Clone" title="Clone" onClick={() => setEditing({ uuid: null, row, clone: true })}>
                        <CopyPlus size={15} />
                      </button>
                    </>
                  ) : null}
                  {spec.del ? (
                    <button type="button" className="icon danger" aria-label="Delete" title="Delete" onClick={() => remove([row.uuid])}>
                      <Trash2 size={15} />
                    </button>
                  ) : null}
                </td>
              </tr>
            ))}
            {!shown.length ? (
              <tr>
                <td colSpan={columns.length + 3} className="empty">
                  {query ? `No ${spec.noun} matches “${query}”.` : `No ${spec.noun} entries yet.`}
                  {!query && spec.add ? " Use Add to create the first one." : ""}
                </td>
              </tr>
            ) : null}
          </tbody>
        </table>
      </div>
      <footer className="grid-foot">
        {spec.add ? (
          <button type="button" className="btn primary" onClick={() => setEditing({ uuid: null, row: null })}>
            <Plus size={15} /> Add
          </button>
        ) : null}
        {picked.size && spec.del ? (
          <button type="button" className="btn danger" onClick={() => remove([...picked])}>
            <Trash2 size={15} /> Delete {picked.size}
          </button>
        ) : null}
        {spec.keyPair ? <span className="faint small"><KeyRound size={13} /> Keys can be generated in the dialog.</span> : null}
        <div className="grow" />
        <span className="faint small">
          {filtered.length ? `${size ? page * size + 1 : 1}–${size ? Math.min(filtered.length, page * size + size) : filtered.length} of ${filtered.length}` : "0 entries"}
        </span>
        <select aria-label="Rows per page" value={size} onChange={(event) => { setSize(Number(event.target.value)); setPage(0); }}>
          {[50, 100, 200, 500, 1000, 0].map((n) => (
            <option key={n} value={n}>
              {n || "All"}
            </option>
          ))}
        </select>
        <button type="button" className="icon" aria-label="Previous page" disabled={page === 0} onClick={() => setPage(page - 1)}>
          <ChevronLeft size={16} />
        </button>
        <button type="button" className="icon" aria-label="Next page" disabled={page >= pages - 1} onClick={() => setPage(page + 1)}>
          <ChevronRight size={16} />
        </button>
        {spec.apply && !needsApply ? <ApplyNow url={spec.apply} /> : null}
      </footer>
      {editing ? (
        <EditDialog
          spec={spec}
          api={api}
          dialog={dialog}
          editing={editing}
          advanced={view.advanced}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            if (spec.apply) setNeedsApply(true);
            reload();
          }}
        />
      ) : null}
    </>
  );
}

function EditDialog({ spec, api, dialog, editing, onClose, onSaved, advanced: pageAdvanced }) {
  const toast = useToast();
  const [state, setState] = useState(null);
  const [liveOptions, setLiveOptions] = useState({});
  const [errors, setErrors] = useState({});
  const [advanced, setAdvanced] = useState(pageAdvanced);
  const [pending, start] = useTransition();
  const title = `${editing.uuid ? "Edit" : "Add"} ${spec.noun}`;

  // Load the full record (get_x/{uuid}) or the model defaults (get_x).
  useEffect(() => {
    let live = true;
    const url = editing.uuid || editing.clone ? `${api.get}/${editing.row.uuid}` : api.get;
    getJson(url)
      .catch(() => ({}))
      .then((response) => {
        if (!live) return;
        const record = response?.[spec.recordKey];
        const base = record && typeof record === "object" ? record : editing.row ?? spec.blank ?? {};
        const lists = {};
        const flat = {};
        for (const [key, value] of Object.entries(base)) {
          if (key === "uuid") continue;
          if (isOptionDict(value)) {
            // getBase list field: selected keys, options (with optgroups) from the reply.
            const list = fromOptionDict(value);
            flat[key] = list.value;
            lists[key] = list.options;
          } else if (value == null || typeof value !== "object") {
            flat[key] = value == null ? "" : String(value);
          }
        }
        if (!record && !editing.row) Object.assign(flat, spec.blank ?? {});
        setLiveOptions(lists);
        setState(flat);
      });
    return () => {
      live = false;
    };
  }, [api.get, editing, spec.recordKey, spec.blank]);

  if (state === null) {
    return (
      <Modal title={title} onClose={onClose}>
        <Skeleton rows={6} />
      </Modal>
    );
  }

  const keys = Object.keys(state);
  const rows = [];
  if (dialog) {
    for (const field of dialog.fields) {
      if (field.header) {
        rows.push(field);
        continue;
      }
      const key = field.id.split(".").slice(1).join(".");
      if (key in state) rows.push(liveOptions[key] ? { ...field, key, options: liveOptions[key] } : { ...field, key });
    }
  }
  const covered = new Set(rows.map((row) => row.key));
  for (const key of keys) {
    if (!covered.has(key)) rows.push({ id: `${spec.recordKey}.${key}`, key, label: humanize(key), type: "text", advanced: Boolean(dialog), ...(liveOptions[key] ? { options: liveOptions[key] } : {}) });
  }
  const advancedCount = rows.filter((row) => !row.header && row.advanced).length;
  const invalid = rows.some((row) => !row.header && localCheck(row, state[row.key]) && state[row.key] !== "");

  function save(event) {
    event.preventDefault();
    start(async () => {
      const url = editing.uuid ? `${api.set}/${editing.uuid}` : api.add;
      const response = await postJson(url, { [spec.recordKey]: state });
      if (!saved(response)) {
        setErrors(response?.validations ?? {});
        toast(failure(response, "Save failed."), "bad");
        return;
      }
      toast(`${humanize(spec.noun)} saved.`);
      onSaved();
    });
  }

  async function generate() {
    const response = await getJson(spec.keyPair);
    if (response?.privkey && response?.pubkey) setState((current) => ({ ...current, privkey: response.privkey, pubkey: response.pubkey }));
    else toast(failure(response, "Key generation failed."), "bad");
  }

  const errorFor = (key) => {
    const hit = Object.entries(errors).find(([name]) => name === key || name.endsWith(`.${key}`));
    return hit ? (Array.isArray(hit[1]) ? hit[1].join(" ") : hit[1]) : "";
  };

  let lastHeader = null;
  return (
    <Modal
      title={title}
      onClose={onClose}
      wide={rows.length > 8}
      footer={
        <>
          {advancedCount ? (
            <label className="inline-switch">
              <Switch checked={advanced} label="Advanced mode" onChange={setAdvanced} /> Advanced mode
            </label>
          ) : null}
          {spec.keyPair ? (
            <button type="button" className="btn" onClick={generate}>
              <KeyRound size={15} /> Generate keys
            </button>
          ) : null}
          <div className="grow" />
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" form="edit-dialog" className="btn primary" disabled={pending || invalid}>
            {pending ? <LoaderCircle size={15} className="spin" /> : null} Save
          </button>
        </>
      }
    >
      <form id="edit-dialog" onSubmit={save} className="dialog-form">
        {rows.map((row, index) => {
          if (row.header) {
            lastHeader = row;
            return row.advanced && !advanced ? null : <h3 key={`h${index}`} className="dialog-header">{row.header}</h3>;
          }
          if ((row.advanced || lastHeader?.advanced) && !advanced) return null;
          return (
            <Field
              key={row.key}
              field={row}
              value={state[row.key]}
              onChange={(value) => setState((current) => ({ ...current, [row.key]: value }))}
              error={errorFor(row.key)}
            />
          );
        })}
      </form>
    </Modal>
  );
}
