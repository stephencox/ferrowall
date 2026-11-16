"""Compare cmpsig2 signatures: visible text (select options excluded), dropdown option
lists, and the API calls each page made on a fresh load."""
import json, re, sys
S = sys.argv[1]
pages = json.load(open(f"{S}/chrome/pages.json"))
sigs = {}
for line in open(f"{S}/chrome/sigs4.jsonl"):
    try: d = json.loads(line)
    except Exception: continue
    sigs[(d["key"], d["side"])] = d
SHELL_PHP = {"/api/core/menu/search/", "/api/core/system/status"}
SHELL_RUST = {"/api/core/auth/login", "/api/interfaces/legacy_interface/menu", "/api/firewall/nat_out/menu", "/api/core/system/general", "/api/core/system/status"}
norm = lambda s: re.sub(r"[\s:*]+$", "", re.sub(r"\s+", " ", s.replace(" ", " "))).strip().lower()
canon = lambda a: re.sub(r"/[0-9a-f-]{36}$", "/UUID", a).rstrip("/").replace("_", "").lower()
PLACEHOLDER = {"", "nothing selected", "add…", "none", "all"}
only = set(sys.argv[2:])
rows, server_rendered = [], 0
prev_rust = set()
for i, url in enumerate(pages):
    k = str(i)
    if only and k not in only: continue
    p, r = sigs.get((k, "10440")), sigs.get((k, "10443"))
    if not p or not r:
        rows.append((i, url, "NOT CAPTURED", [], [], [], [])); continue
    # A bootstrap-select button shows the selected option; a native select shows it too.
    rtext = norm(r["text"]) + " | " + " | ".join(norm(o) for s in r["selects"] for o in s.get("selected", []))
    missing = []
    for field in ("heads", "tabs", "th", "labels", "buttons"):
        for s in p[field]:
            n = norm(s)
            if n and len(n) > 1 and n not in rtext and n not in missing:
                missing.append(n)
    # Dropdowns: every PHP option must be offered by some Rust dropdown (or, for a
    # multiple select, be shown as a picked chip).
    rsel = [{norm(o) for o in s["options"]} for s in r["selects"]]
    rall = set().union(*rsel) if rsel else set()
    selmiss = []
    for s in p["selects"]:
        want = {norm(o) for o in s["options"]} - PLACEHOLDER
        if not want: continue
        if s["multiple"]:
            lost = sorted(o for o in want if o not in rall and o not in rtext)
        else:
            best = max(rsel, key=lambda have: len(want & have), default=set())
            lost = sorted(want - best)
        if lost:
            selmiss.append(f"{len(lost)}/{len(want)} e.g. {lost[:4]}")
        # A multiple select must start on the same picks (a picked chip or a checked entry).
        if s["multiple"]:
            rpicked = {norm(o) for rs in r["selects"] for o in rs.get("selected", [])}
            lostpick = [norm(o) for o in s.get("selected", []) if norm(o) not in PLACEHOLDER and norm(o) not in rpicked and norm(o) not in rtext]
            if lostpick:
                selmiss.append(f"starts with {lostpick[:3]} picked in PHP")
        # The value a single select starts on must be one Rust starts on too.
        chosen = [norm(o) for o in s.get("selected", [])]
        if not s["multiple"] and chosen and chosen[0] not in PLACEHOLDER:
            if not any(chosen[0] in [norm(o) for o in rs.get("selected", [])] for rs in r["selects"]):
                selmiss.append(f"starts on {chosen[0]!r} in PHP")
    # Field values: every value PHP shows in a field, Rust shows in one too (or as text).
    # Key material both pages generate afresh on every load (WireGuard key pairs) is masked.
    KEY = re.compile(r"[a-z0-9+/]{43}=")
    rvals = [KEY.sub("<key>", norm(v)) for v in r.get("values", [])]
    for v in p.get("values", []):
        n = KEY.sub("<key>", norm(v))
        if n not in rvals and n not in rtext:
            selmiss.append(f"field value {n[:40]!r} not shown")
        elif n in rvals:
            rvals.remove(n)
    # Ticked boxes: as many as PHP, each paired with a Rust one by its row or own label.
    pc, rc = p.get("checked", []), [dict(c) for c in r.get("checked", [])]
    if len(pc) != len(rc):
        selmiss.append(f"{len(pc)} ticked in PHP, {len(rc)} in Rust")
    else:
        keys = lambda c: {norm(c.get("row", "")), norm(c.get("own", ""))} - {""}
        unmatched = []
        for c in pc:
            hit = next((x for x in rc if keys(c) & keys(x)), None) or next((x for x in rc if not keys(x) or not keys(c)), None)
            if hit is None:
                unmatched.append(sorted(keys(c)))
            else:
                rc.remove(hit)
        if unmatched:
            selmiss.append(f"ticked in PHP, not in Rust: {unmatched[:3]}")
    # Grid rows switched on and off.
    if (p.get("rowsOn"), p.get("rowsOff")) != (r.get("rowsOn"), r.get("rowsOff")):
        selmiss.append(f"grid rows on/off PHP {p.get('rowsOn')}/{p.get('rowsOff')}, Rust {r.get('rowsOn')}/{r.get('rowsOff')}")
    papi = {canon(a) for a in p["api"]} - {canon(s) for s in SHELL_PHP}
    rapi = {canon(a) for a in r["api"] if "stream" not in a} - {canon(s) for s in SHELL_RUST}
    rapi -= {a for a in prev_rust if "/log" in a and a not in papi}
    prev_rust = {canon(a) for a in r["api"]}
    base = url.split("#")[0].split("?")[0]
    landed = p["url"].split("#")[0].split("?")[0]   # where PHP ended up (a menu link may redirect)
    if ".php" in base or base == "/" or landed.endswith(".php"):
        extra = rapi - papi
        if extra: server_rendered += 1
        rapi &= papi   # PHP renders these server-side; the SPA reads the same data over the API
    ok = not missing and not selmiss and papi == rapi
    rows.append((i, url, "ok" if ok else "DIFF", missing, selmiss, sorted(papi - rapi), sorted(rapi - papi)))
for i, url, verdict, missing, selmiss, php_only, rust_only in rows:
    if verdict == "ok": continue
    print(f"{i} {url} {verdict}")
    if missing: print("   php text not in rust:", missing[:12])
    if selmiss: print("   php dropdown options not in rust:", selmiss[:4])
    if php_only: print("   api php-only:", php_only)
    if rust_only: print("   api rust-only:", rust_only)
print("pages:", len(rows), "ok:", sum(1 for r in rows if r[2] == "ok"), "diff:", sum(1 for r in rows if r[2] == "DIFF"),
      "not captured:", sum(1 for r in rows if r[2] == "NOT CAPTURED"), "| server-rendered PHP pages where the SPA reads over the API:", server_rendered)
