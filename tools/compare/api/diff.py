import json, sys
base = sys.argv[1]
calls = json.load(open(f"{base}/calls.json"))
def load(side, i):
    text = open(f"{base}/{side}/{i}.json").read()
    if side == "php":
        # PHP escapes JSON for session (cookie) clients only; API clients, like ours, get it raw.
        text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
    try: return json.loads(text, object_pairs_hook=lambda pairs: pairs)
    except Exception: return ("RAW", text[:200])
def walk(a, b, path, out):
    if len(out) > 6: return
    if isinstance(a, list) and a and isinstance(a[0], tuple) or a == [] and isinstance(b, list) and b and isinstance(b[0], tuple):
        pass
    isobj = lambda v: isinstance(v, list) and all(isinstance(x, tuple) and len(x) == 2 and isinstance(x[0], str) for x in v) and v != []
    if isobj(a) and isobj(b):
        ka, kb = [k for k, _ in a], [k for k, _ in b]
        if set(ka) != set(kb):
            out.append(f"{path}: keys php-only {sorted(set(ka)-set(kb))[:6]} rust-only {sorted(set(kb)-set(ka))[:6]}")
        elif ka != kb:
            out.append(f"{path}: key ORDER php {ka[:8]} rust {kb[:8]}")
        db = dict(b)
        for k, v in a:
            if k in db: walk(v, db[k], f"{path}.{k}", out)
    elif isinstance(a, list) and isinstance(b, list) and not isobj(a) and not isobj(b):
        if len(a) != len(b): out.append(f"{path}: list len php {len(a)} rust {len(b)}")
        for i, (x, y) in enumerate(zip(a, b)): walk(x, y, f"{path}[{i}]", out)
    elif a != b and not (isinstance(a, (int, float, str)) and isinstance(b, (int, float, str)) and str(a) == str(b)):
        out.append(f"{path}: php {json.dumps(a)[:90]} rust {json.dumps(b)[:90]}")
for i, call in enumerate(calls):
    out = []
    walk(load("php", i), load("rust", i), "", out)
    print(("OK   " if not out else "DIFF ") + " ".join(call[:2]))
    for line in out: print("     ", line)
