#!/bin/sh
# On the throwaway VM only: stages what `sh tools/goldens/http.sh history_` seeds once its
# own setup has saved (the `history_seed` case runs /tmp/history-seed/seed.sh): the config's
# backups moved aside to /conf/backup.keep, and three known ones in their place
# (testdata/diff's masked configs) with fixed times, which the HTTP replay recreates. The
# revert restores a fourth, the clean config (`history_seed_revert`), so root keeps its password.
#   sh tools/goldens/history_seed.sh          # stage, then record
#   sh tools/goldens/history_seed.sh restore  # the VM's own backups back
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
DIFF=$ROOT/crates/ferrowall-api/testdata/diff
PORT=10122
ssh_box() { sshpass -e ssh -n -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
guest() { ssh_box -p $PORT root@127.0.0.1 "$1"; }
if [ "${1:-}" = restore ]; then
  guest "test -d /conf/backup.keep && rm -rf /conf/backup && mv /conf/backup.keep /conf/backup; rm -rf /tmp/history-seed"
  exit 0
fi
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
cp "$DIFF/backup01.old" "$WORK/config-1795000001.1.xml"
cp "$DIFF/backup01.new" "$WORK/config-1795000002.2.xml"
cp "$DIFF/backup02.new" "$WORK/config-1795000003.3.xml"
cat > "$WORK/seed.sh" <<'GUEST'
set -e
test ! -e /conf/backup.keep
mv /conf/backup /conf/backup.keep
mkdir -m 0750 /conf/backup
cp /tmp/history-seed/config-*.xml /conf/backup/
cd /conf/backup
chmod 0640 config-*.xml
touch -t 202611010000.01 config-1795000001.1.xml
touch -t 202611010000.02 config-1795000002.2.xml
touch -t 202611010000.03 config-1795000003.3.xml
GUEST
# The clean config the revert case restores as the fourth backup (history_seed_revert).
guest "rm -rf /tmp/history-seed && mkdir /tmp/history-seed && cp /conf/config.xml /tmp/cfg.before"
scp_box -P $PORT "$WORK"/* root@127.0.0.1:/tmp/history-seed/
