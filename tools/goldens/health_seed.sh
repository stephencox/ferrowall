#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): the Health lab, one RRD
# file the system health actions read; no config section:
#   - /var/db/rrd/lab-traffic.rrd, made as scripts/health/library/OPNsense/RRD/Types/Traffic.php
#     makes an interface's (8 COUNTER datasets, heartbeat 120, 0 to 2500000000; Base.php's
#     step 60 and its four AVERAGE archives), started at 1767225540 and updated 30 times a
#     minute apart from 1767225600 (2026-01-01 00:00 UTC), each counter k rising by
#     (k + 1) * 600 a minute; the first five updates leave every counter but the first
#     unknown, so fetchData.py's leading-unknown `break` shows in its answer.
# No interface is called `lab`, so the stock cron (updaterrd.php) never touches the file and
# `health fetch lab-traffic.rrd` answers the same on every run. `scratch.sh reset` undoes it.
#   sh tools/goldens/health_seed.sh lab
set -eu
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"

case "${1:-lab}" in
  lab)
    ssh_box -p $PORT root@127.0.0.1 sh <<'GUEST'
set -eu
rrd=/var/db/rrd/lab-traffic.rrd
rm -f "$rrd"
ds=""
for name in inpass outpass inblock outblock inpass6 outpass6 inblock6 outblock6; do
  ds="$ds DS:$name:COUNTER:120:0:2500000000"
done
/usr/local/bin/rrdtool create "$rrd" --step 60 --start 1767225540 $ds \
  RRA:AVERAGE:0.5:1:1200 RRA:AVERAGE:0.5:5:720 RRA:AVERAGE:0.5:60:1860 RRA:AVERAGE:0.5:1440:2284
minute=0
while [ $minute -lt 30 ]; do
  values=""
  k=0
  while [ $k -lt 8 ]; do
    if [ $k -gt 0 ] && [ $minute -lt 5 ]; then
      values="$values:U"
    else
      values="$values:$(( (k + 1) * 600 * minute ))"
    fi
    k=$((k + 1))
  done
  /usr/local/bin/rrdtool update "$rrd" "$((1767225600 + 60 * minute))$values"
  minute=$((minute + 1))
done
GUEST
    ;;
  *) echo "usage: health_seed.sh lab" >&2; exit 2 ;;
esac
