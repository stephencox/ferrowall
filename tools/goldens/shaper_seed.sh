#!/bin/sh
# Firewall: Shaper items on the throwaway VM for the parity run, made through the stock API
# (both GUIs read the same config.xml there): a pipe at 1000 Mbit/s, a queue on it and a rule
# for source 192.0.2.0/24 on LAN (no lab traffic comes from there), then Apply.
#   sh tools/goldens/shaper_seed.sh
# `scratch.sh reset` undoes it.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
ssh_box -p $PORT root@127.0.0.1 sh <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
post() {
  answer=$(curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1")
  echo "$1: $answer" >&2
  case "$answer" in *'"result":"saved"'*|*'"status":"ok"'*) ;; *) exit 1 ;; esac
  echo "$answer" | php -r 'echo json_decode(stream_get_contents(STDIN), true)["uuid"] ?? "";'
}
pipe=$(post trafficshaper/settings/add_pipe '{"pipe":{"enabled":"1","bandwidth":"1000","bandwidthMetric":"Mbit","description":"lab pipe"}}')
queue=$(post trafficshaper/settings/add_queue "{\"queue\":{\"enabled\":\"1\",\"pipe\":\"$pipe\",\"weight\":\"100\",\"description\":\"lab queue\"}}")
post trafficshaper/settings/add_rule "{\"rule\":{\"enabled\":\"1\",\"sequence\":\"10\",\"interface\":\"lan\",\"proto\":\"ip\",\"source\":\"192.0.2.0/24\",\"destination\":\"any\",\"target\":\"$queue\",\"description\":\"lab rule\"}}" >/dev/null
post trafficshaper/service/reconfigure '{}' >/dev/null
GUEST
echo "the Shaper's lab pipe, queue and rule made and applied"
