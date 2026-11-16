import { use, useDeferredValue, useState } from "react";
import { Braces, Search } from "lucide-react";
import { useRead } from "../lib/api.js";
import { humanize, isFixture } from "../lib/meta.js";
import { SampleTag } from "./ui.jsx";

export function ReadPanel({ read }) {
  const data = use(useRead(read.url, read.method));
  const [raw, setRaw] = useState(false);
  const failed = data?.errorMessage || data?.status === "failed" || data?.result === "failed";
  return (
    <section className="panel">
      <header className="panel-head">
        <h2>{read.label}</h2>
        {isFixture(read.url) ? <SampleTag /> : null}
        <div className="grow" />
        <button type="button" className={raw ? "icon on" : "icon"} aria-pressed={raw} title="Show the API response" aria-label="Show the API response" onClick={() => setRaw(!raw)}>
          <Braces size={15} />
        </button>
      </header>
      {raw ? (
        <pre className="raw">
          <span className="faint">{`${read.method ?? "GET"} ${read.url}\n\n`}</span>
          {JSON.stringify(data, null, 2)}
        </pre>
      ) : failed ? (
        <div className="notice bad">
          <p>{data.errorMessage || data.status_msg || "The firewall did not answer this read."}</p>
        </div>
      ) : (
        <Present value={data} />
      )}
    </section>
  );
}

const hidden = (key) => key.startsWith("%") || key === "status" || key === "current" || key === "rowCount" || key === "total";

export function Present({ value, depth = 0 }) {
  if (value == null || value === "") return <p className="faint">No data.</p>;
  if (Array.isArray(value)) return <DataTable rows={value} />;
  if (typeof value === "object") {
    if (Array.isArray(value.rows)) return <DataTable rows={value.rows} />;
    const entries = Object.entries(value).filter(([key]) => !hidden(key));
    const tables = entries.filter(([, item]) => Array.isArray(item) && item.some((row) => row && typeof row === "object"));
    const scalars = entries.filter(([, item]) => !tables.some(([, other]) => other === item));
    return (
      <>
        {scalars.length ? (
          <dl className="sheet">
            {scalars.map(([key, item]) => (
              <div key={key}>
                <dt>{humanize(key)}</dt>
                <dd>{item != null && typeof item === "object" ? depth < 2 ? <Present value={item} depth={depth + 1} /> : JSON.stringify(item) : String(item)}</dd>
              </div>
            ))}
          </dl>
        ) : null}
        {tables.map(([key, item]) => (
          <div key={key} className="subtable">
            {entries.length > 1 ? <h3>{humanize(key)}</h3> : null}
            <DataTable rows={item} />
          </div>
        ))}
      </>
    );
  }
  return <p>{String(value)}</p>;
}

function cell(value) {
  if (value == null) return "";
  if (typeof value === "object") {
    if (Array.isArray(value)) return value.map((item) => (item && typeof item === "object" ? Object.values(item).join(" ") : item)).join(", ");
    return Object.entries(value).map(([k, v]) => `${k}: ${typeof v === "object" ? "…" : v}`).join(", ");
  }
  return String(value);
}

function DataTable({ rows }) {
  const [query, setQuery] = useState("");
  const deferred = useDeferredValue(query);
  const objects = rows.filter((row) => row && typeof row === "object" && !Array.isArray(row));
  if (!rows.length) return <p className="faint empty-line">No entries.</p>;
  if (!objects.length) {
    return (
      <ul className="plain">
        {rows.map((row, index) => (
          <li key={index}>{String(row)}</li>
        ))}
      </ul>
    );
  }
  const columns = [...new Set(objects.flatMap((row) => Object.keys(row).filter((key) => !hidden(key) && key !== "uuid")))].slice(0, 8);
  const needle = deferred.trim().toLowerCase();
  const shown = needle ? objects.filter((row) => columns.some((key) => cell(row[key]).toLowerCase().includes(needle))) : objects;
  return (
    <>
      {objects.length > 8 ? (
        <label className="search-box inline">
          <Search size={15} />
          <input value={query} placeholder="Filter" onChange={(event) => setQuery(event.target.value)} />
        </label>
      ) : null}
      <div className="table-wrap">
        <table>
          <thead>
            <tr>
              {columns.map((column) => (
                <th key={column}>{humanize(column)}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {shown.map((row, index) => (
              <tr key={row.uuid || row.id || index}>
                {columns.map((column) => (
                  <td key={column} className={/(^|[_-])(ip|addr|address|mac|gateway|destination|net|ipaddr|interface)([_-]|$)/i.test(column) ? "mono" : ""}>
                    {cell(row[column])}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}
