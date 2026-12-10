#!/bin/sh
# Records crates/ferrowall-api/testdata/diagnostics/golden.json and configd.json with
# diagnostics.php, on the throwaway VM only (SSH on 10122).
#   sh tools/goldens/diagnostics.sh
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
DATA=$ROOT/crates/ferrowall-api/testdata/diagnostics
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
scp_box -P 10122 "$ROOT/tools/goldens/diagnostics.php" "$DATA/cases.json" root@127.0.0.1:/tmp/ >/dev/null
echo 'php /tmp/diagnostics.php /tmp/cases.json' | ssh_box -p 10122 root@127.0.0.1 sh > "$WORK/recorded.json"
python3 -I - "$WORK/recorded.json" "$DATA" <<'PY'
import json, sys
recorded = json.load(open(sys.argv[1]))
for name in ("golden", "configd"):
    with open(f"{sys.argv[2]}/{name}.json", "w") as handle:
        json.dump(recorded[name], handle, indent=1, ensure_ascii=False)
        handle.write("\n")
PY
sh "$ROOT/tools/goldens/record.sh" no_keys "$DATA/golden.json"
sh "$ROOT/tools/goldens/record.sh" no_keys "$DATA/configd.json"
echo "testdata/diagnostics/golden.json testdata/diagnostics/configd.json"
