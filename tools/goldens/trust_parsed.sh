#!/bin/sh
# Records what the Trust helper (port/files/ferrowall-trust.php, OPNsense's Store::parseX509()
# and parseCSR()) answers for every certificate and request the Trust HTTP recordings and
# testdata/trust/*.pem hold, on the throwaway VM only (SSH on 10122), into
# crates/ferrowall-api/testdata/trust/parsed.json and parsed_csr.json (each PEM to its answer),
# which tests/http/trust_ca_fixture.rs answers the helper's `parse` with. Record it after the
# `trust_` HTTP cases, with the port helpers installed (sh port/test/configure.sh).
#   sh tools/goldens/trust_parsed.sh
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
DATA=$ROOT/crates/ferrowall-api/testdata
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

python3 -I - "$DATA" "$WORK/input.json" <<'PY'
import glob, json, re, sys
data, out = sys.argv[1:3]
strings = []
def walk(value):
    if isinstance(value, str):
        strings.append(value)
    elif isinstance(value, dict):
        for item in value.values():
            walk(item)
    elif isinstance(value, list):
        for item in value:
            walk(item)
for path in sorted(glob.glob(f"{data}/http/trust_*.json")):
    body = json.load(open(path))["body"]
    try:
        walk(json.loads(body))
    except ValueError:
        strings.append(body)
strings += [open(path).read() for path in sorted(glob.glob(f"{data}/trust/*.pem"))]
def blocks(label):
    found = []
    for text in strings:
        for pem in re.findall(r"-----BEGIN %s-----.*?-----END %s-----" % (label, label), text, re.S):
            pem += "\n"
            if pem not in found:
                found.append(pem)
    return found
json.dump({"x509": blocks("CERTIFICATE"), "csr": blocks("CERTIFICATE REQUEST")}, open(out, "w"))
PY
scp_box -P 10122 "$WORK/input.json" root@127.0.0.1:/tmp/ferrowall-trust-parse.json >/dev/null
echo 'configctl ferrowall trust parse /tmp/ferrowall-trust-parse.json' \
  | ssh_box -p 10122 root@127.0.0.1 sh > "$WORK/answer.json"
python3 -I - "$WORK/input.json" "$WORK/answer.json" "$DATA/trust" <<'PY'
import json, sys
asked, answered, out = json.load(open(sys.argv[1])), json.load(open(sys.argv[2])), sys.argv[3]
for kind, name in (("x509", "parsed.json"), ("csr", "parsed_csr.json")):
    pairs = {pem: result for pem, result in zip(asked[kind], answered[kind]) if result is not False}
    with open(f"{out}/{name}", "w") as handle:
        json.dump(pairs, handle, indent=1)
        handle.write("\n")
    print(f"testdata/trust/{name}: {len(pairs)} of {len(asked[kind])}")
PY
sh "$ROOT/tools/goldens/record.sh" no_keys "$DATA/trust/parsed.json"
sh "$ROOT/tools/goldens/record.sh" no_keys "$DATA/trust/parsed_csr.json"
