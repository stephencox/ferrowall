import { useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { CornerDownLeft, FileText, LogOut, Moon, Search, SlidersHorizontal, ToggleRight } from "lucide-react";
import { pageList, settingIndex } from "../lib/meta.js";

function score(text, tokens) {
  const hay = text.toLowerCase();
  let total = 0;
  for (const token of tokens) {
    const at = hay.indexOf(token);
    if (at < 0) return -1;
    total += at === 0 || hay[at - 1] === " " || hay[at - 1] === ":" ? 3 : 1;
  }
  return total;
}

export function Palette({ onClose, onPage, onSetting, actions }) {
  const [query, setQuery] = useState("");
  const deferred = useDeferredValue(query);
  const [active, setActive] = useState(0);
  const input = useRef(null);
  const list = useRef(null);

  useEffect(() => input.current?.focus(), []);

  const results = useMemo(() => {
    const tokens = deferred.trim().toLowerCase().split(/\s+/).filter(Boolean);
    const pages = pageList
      .filter((page) => !page.external && !page.logout)
      .map((page) => ({ kind: "page", page, text: page.trail.join(": "), score: tokens.length ? score(page.trail.join(": "), tokens) : 1 }))
      .filter((item) => item.score >= 0)
      .sort((a, b) => b.score - a.score + (b.page.ported - a.page.ported) * 0.5);
    const settings = tokens.length
      ? settingIndex()
          .map((item) => ({ kind: "setting", item, text: item.label, score: score(`${item.label} ${item.page.trail.join(" ")}`, tokens) }))
          .filter((item) => item.score >= 0)
          .sort((a, b) => b.score - a.score)
          .slice(0, 12)
      : [];
    const commands = actions
      .map((action) => ({ kind: "action", action, text: action.label, score: tokens.length ? score(action.label, tokens) : 0 }))
      .filter((item) => (tokens.length ? item.score >= 0 : true));
    return [
      { title: "Pages", items: pages.slice(0, tokens.length ? 8 : 6) },
      { title: "Settings", items: settings },
      { title: "Actions", items: commands },
    ].filter((group) => group.items.length);
  }, [deferred, actions]);

  const flat = results.flatMap((group) => group.items);
  useEffect(() => setActive(0), [deferred]);
  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
  }, [active]);

  function run(item) {
    if (!item) return;
    onClose();
    if (item.kind === "page") onPage(item.page.url);
    else if (item.kind === "setting") onSetting(item.item);
    else item.action.run();
  }

  let index = -1;
  return (
    <div className="palette-veil" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <div className="palette" role="dialog" aria-modal="true" aria-label="Search pages and settings">
        <div className="palette-input">
          <Search size={18} />
          <input
            ref={input}
            value={query}
            placeholder="Search pages, settings and actions"
            role="combobox"
            aria-expanded="true"
            aria-controls="palette-list"
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape") onClose();
              if (event.key === "ArrowDown") {
                event.preventDefault();
                setActive((n) => Math.min(flat.length - 1, n + 1));
              }
              if (event.key === "ArrowUp") {
                event.preventDefault();
                setActive((n) => Math.max(0, n - 1));
              }
              if (event.key === "Enter") run(flat[active]);
            }}
          />
          <kbd>Esc</kbd>
        </div>
        <div className="palette-list" id="palette-list" role="listbox" ref={list}>
          {results.map((group) => (
            <div key={group.title}>
              <p className="palette-group">{group.title}</p>
              {group.items.map((item) => {
                index += 1;
                const mine = index;
                const selected = mine === active;
                return (
                  <button
                    key={`${item.kind}-${item.text}-${item.page?.url ?? item.item?.field ?? ""}`}
                    type="button"
                    role="option"
                    aria-selected={selected}
                    className={selected ? "palette-item on" : "palette-item"}
                    onMouseMove={() => setActive(mine)}
                    onClick={() => run(item)}
                  >
                    {item.kind === "page" ? <FileText size={16} /> : item.kind === "setting" ? <ToggleRight size={16} /> : item.action.icon}
                    <span className="palette-text">
                      {item.kind === "page" ? (
                        <>
                          <span className="faint">{item.page.trail.slice(0, -1).join(": ")}: </span>
                          {item.page.title}
                        </>
                      ) : item.kind === "setting" ? (
                        <>
                          {item.item.label}
                          <span className="faint"> in {item.item.page.trail.join(": ")}</span>
                        </>
                      ) : (
                        item.text
                      )}
                    </span>
                    {item.kind === "page" && !item.page.ported ? <span className="tag quiet">Not ported</span> : null}
                    {selected ? <CornerDownLeft size={14} className="faint" /> : null}
                  </button>
                );
              })}
            </div>
          ))}
          {!flat.length ? <p className="palette-empty">Nothing matches “{query}”. Try a page name such as “rules”, or a setting such as “DNSSEC”.</p> : null}
        </div>
      </div>
    </div>
  );
}

export const paletteIcons = { Moon, SlidersHorizontal, LogOut };
