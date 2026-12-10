#!/bin/sh
# Records configd's answers to the log page's boot-log events, on the throwaway VM only (SSH on
# 10122), into crates/ferrowall-api/testdata/log/configd.json, which tests/http/log.rs answers
# with. Each event is sent to configd's socket as configdpRun() sends it (configctl would pass
# the quotes on literally). Record it in the same boot as the `log_` HTTP cases: the boot log
# stays as it is after boot.
#   sh tools/goldens/log_configd.sh
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT=$ROOT/crates/ferrowall-api/testdata/log/configd.json
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
ssh_box -p 10122 root@127.0.0.1 sh > "$OUT.new" <<'GUEST'
python3 - <<'PY'
import json, socket
events = {
    "search": "system diag log '20' '0' '' 'core' 'boot' '' '0'",
    "filtered": "system diag log '5' '5' 'cpu' 'core' 'boot' 'Notice,Informational' '0'",
    "all": "system diag log '5000' '0' '' 'core' 'boot' '' '0'",
    "unknown": "system diag log '10' '0' '' 'core' 'nosuchscope' '' '0'",
    "export": "system diag log_stream '0' '0' 'unbound' 'core' 'boot' '' '0'",
}
result = {}
for name, event in events.items():
    connection = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    connection.connect("/var/run/configd.socket")
    connection.sendall(event.encode())
    data = b""
    while not data.endswith(b"\0\0\0"):
        chunk = connection.recv(65536)
        if not chunk:
            break
        data += chunk
    connection.close()
    result[name] = {"event": event, "answer": data.rstrip(b"\0").decode()}
print(json.dumps(result, indent=1))
PY
GUEST
python3 -c "import json, sys; json.load(open(sys.argv[1]))" "$OUT.new"
mv "$OUT.new" "$OUT"
sh "$ROOT/tools/goldens/record.sh" no_keys "$OUT"
echo "testdata/log/configd.json"
