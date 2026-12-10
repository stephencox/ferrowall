#!/bin/sh
# Records what the throwaway VM's own `/usr/bin/diff -u` prints (FreeBSD 15.1: libdiff's
# Myers) for crates/ferrowall-api/testdata/diff/, on the throwaway VM only (SSH on 10122):
# twenty pairs of consecutive backups from /conf/backup, each after one real save, and the
# stress pairs tools/goldens/diff_stress.py builds (moved blocks, repeated lines, empty
# files, a missing final newline, small inputs and large ones). Password hashes and private
# keys are masked on the guest before diffing (as [hash] and masked: the files stay XML), so
# the output is diff's own on the files kept.
#
#   sh tools/goldens/diffs.sh
#
# Each pair is <name>.old, <name>.new and <name>.diff (diff -u old new, as BackupController
# runs it: the old file first).
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT=$ROOT/crates/ferrowall-api/testdata/diff
PORT=10122
ssh_box() { sshpass -e ssh -n -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

python3 -I "$ROOT/tools/goldens/diff_stress.py" "$WORK/stress"
ssh_box -p $PORT root@127.0.0.1 "rm -rf /tmp/goldendiff; mkdir -p /tmp/goldendiff/stress"
scp_box -P $PORT "$WORK"/stress/* root@127.0.0.1:/tmp/goldendiff/stress/
cat > "$WORK/run.sh" <<'GUEST'
set -e
cd /tmp/goldendiff
mask() {
  sed -E -e 's/[$](2[aby]|6|5|1)[$][^<"]*/[hash]/g' -e 's#<prv>[^<]*</prv>#<prv>masked</prv>#g' "$1"
}
ls /conf/backup | sed -n 's/^config-\(.*\)\.xml$/\1/p' | sort -n | tail -21 > times
i=0
prev=
while read -r t; do
  if [ -n "$prev" ]; then
    i=$((i + 1))
    n=$(printf backup%02d "$i")
    mask "/conf/backup/config-$prev.xml" > "$n.old"
    mask "/conf/backup/config-$t.xml" > "$n.new"
  fi
  prev=$t
done < times
cp stress/* .
for f in *.old; do
  n=${f%.old}
  diff -u "$n.old" "$n.new" > "$n.diff" || [ $? -eq 1 ]
done
GUEST
scp_box -P $PORT "$WORK/run.sh" root@127.0.0.1:/tmp/goldendiff/run.sh
ssh_box -p $PORT root@127.0.0.1 "sh /tmp/goldendiff/run.sh"
ssh_box -p $PORT root@127.0.0.1 "cd /tmp/goldendiff && tar cf - *.old *.new *.diff" | tar xf - -C "$OUT"
ssh_box -p $PORT root@127.0.0.1 "rm -rf /tmp/goldendiff"
if grep -lE 'PRIVATE KEY-----|BEGIN ENCRYPTED|LS0tLS1CRUdJTiBQUklWQVRFIEtFWS|LS0tLS1CRUdJTiBSU0EgUFJJVkFURSBLRVkt|LS0tLS1CRUdJTiBFQyBQUklWQVRFIEtFWS|[$](2[aby]|6|5|1)[$]' "$OUT"/*; then
  echo "a recording holds a key or a hash" >&2
  exit 1
fi
for file in "$OUT"/*.diff; do
  [ -e "$file" ] || continue
  file=${file##*/}
  printf '%s ' "${file%.diff}"
done
echo
