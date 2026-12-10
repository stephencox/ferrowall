#!/bin/sh
# On the throwaway VM only: captures configd's answers for Diagnostics' InterfaceController
# statistics, then records what the controller makes of exactly those (interface_stats.php),
# into crates/ferrowall-api/testdata/diagnostics/interface_stats.json.
#   sh tools/goldens/interface_stats.sh
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
scp_box -P $PORT "$ROOT/tools/goldens/interface_stats.php" root@127.0.0.1:/tmp/interface-stats.php
ssh_box -p $PORT root@127.0.0.1 sh <<'GUEST' > "$ROOT/crates/ferrowall-api/testdata/diagnostics/interface_stats.json"
set -eu
cd /tmp
{
  printf '{'
  first=1
  for action in "interface show protocol" "interface show interfaces" "interface show sockets" \
                "interface dump sockstat" "interface show memory" "interface show bpf" \
                "interface show netisr" "interface list ifconfig"; do
    [ $first = 1 ] || printf ','
    first=0
    printf '"%s":' "$action"
    configctl $action | php -r 'echo json_encode(stream_get_contents(STDIN));'
  done
  printf '}'
} > interface-stats-answers.json
php interface-stats.php interface-stats-answers.json
rm -f interface-stats-answers.json interface-stats.php
GUEST
echo "diagnostics/interface_stats.json"
