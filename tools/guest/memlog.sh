#!/bin/sh
# Every 30 s, write free memory and the top memory users to the serial console
# (QEMU -serial mon:stdio), so `docker logs opn-qemu` keeps a record past a hang.
while :; do
  {
    echo "MEMLOG $(date -u +%H:%M:%S) free_pages=$(sysctl -n vm.stats.vm.v_free_count) procs=$(ps -ax | wc -l | tr -d ' ')"
    ps -axo rss,pid,etime,comm -m | head -9 | sed 's/^/MEMLOG /'
    ps -axo comm | sort | uniq -c | sort -rn | head -6 | sed 's/^/MEMLOG count /'
  } > /dev/ttyu0 2>/dev/null
  sleep 30
done
