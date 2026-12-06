#!/bin/sh
# recipes.txt against the cases and the tests: every case in cases.json is recorded by a
# recipe prefix (the longest that matches it), in the box state its replay sets up (a test file calling
# with_firewall_lab replays on the firewall lab, and so on; one calling none of them on the
# golden box).
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
python3 -I - "$ROOT" <<'PY'
import glob, json, os, re, sys
root = sys.argv[1]
STATES = {"golden", "wireless", "firewall", "rules", "openvpn", "ipsec", "wireguard", "unbound", "unbound_stopped", "dhcp", "dnsmasq", "ntp", "monit", "ids", "portal", "power", "health", "netflow"}
recipes = {}
for number, line in enumerate(open(os.path.join(root, "tools/goldens/recipes.txt")), 1):
    words = line.split("#", 1)[0].split()
    if not words:
        continue
    state, prefixes = words[0], words[1:]
    if state not in STATES or not prefixes:
        sys.exit(f"recipes.txt:{number}: expected a state ({', '.join(sorted(STATES))}) and prefixes")
    for prefix in prefixes:
        if prefix in recipes:
            sys.exit(f"recipes.txt:{number}: {prefix} is listed twice")
        recipes[prefix] = state
cases = [case["name"] for case in json.load(open(os.path.join(root, "crates/ferrowall-api/testdata/http/cases.json")))]
failures = []
state_of = {}
for name in cases:
    matches = [prefix for prefix in recipes if name.startswith(prefix)]
    if not matches:
        failures.append(f"{name}: no prefix")
    else:
        state_of[name] = recipes[max(matches, key=len)]
for path in sorted(glob.glob(os.path.join(root, "crates/ferrowall-api/tests/http/*.rs"))):
    # lab.rs defines the labs; legacy.rs sets up each legacy.sh recording's own "lab".
    if path.endswith(("/lab.rs", "/legacy.rs")):
        continue
    text = open(path).read()
    labs = set(re.findall(r"with_(wireless|firewall|rules|openvpn|ipsec|wireguard|unbound|unbound_stopped|dhcp|dnsmasq|ntp|monit|ids|portal|power|health|netflow)_lab\(", text))
    if len(labs) > 1:
        failures.append(f"{os.path.basename(path)}: more than one lab {sorted(labs)}")
        continue
    want = labs.pop() if labs else "golden"
    for prefix in set(re.findall(r'starts_with\("([a-z0-9_]+)"\)', text)):
        for name in cases:
            if name.startswith(prefix) and name in state_of and state_of[name] != want:
                failures.append(f"{name}: recorded on {state_of[name]}, {os.path.basename(path)} replays it on {want}")
for failure in sorted(set(failures)):
    print(failure, file=sys.stderr)
if failures:
    sys.exit(1)
print(f"recipes: {len(cases)} cases, {len(recipes)} prefixes ok")
PY
