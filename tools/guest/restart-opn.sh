#!/bin/sh
# Start (or restart) the Rust API on 443. Installed under /usr/local/opn-rs.
B=/usr/local/opn-rs
exec >/var/log/opn-api-restart.log 2>&1
[ -f /var/run/opn-api.pid ] && kill "$(cat /var/run/opn-api.pid)" 2>/dev/null
sleep 0.5
env OPNSENSE_MODELS=/usr/local/opnsense/mvc/app/models PATH=/usr/local/bin:/bin:/usr/bin:/usr/sbin:/sbin:/usr/local/sbin \
  daemon -p /var/run/opn-api.pid -o /var/log/opn-api.log \
  $B/opn-api serve --config /conf/config.xml --model $B/Cron.xml \
  --socket /var/run/configd.socket --ui $B/ui --listen 0.0.0.0:443
i=0; while [ "$i" -lt 30 ]; do sockstat -l | grep '\*:443' >/dev/null && break; i=$((i + 1)); sleep 0.2; done
sockstat -l | grep ':443 ' >/dev/null && echo RESTART_OK || echo RESTART_FAILED
