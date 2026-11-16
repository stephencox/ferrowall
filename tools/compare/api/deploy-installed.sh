#!/bin/sh
# Deploy the main repo's FreeBSD opn-api and ui/dist to the installed guest (/usr/local/opn-rs).
set -e
R=$(cd "$(dirname "$0")/../../.." && pwd)
S=${WORK:-/tmp/opn-compare}; mkdir -p $S
CM="-o ControlMaster=auto -o ControlPath=/tmp/opn-ssh-main-%C -o ControlPersist=10m -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ServerAliveInterval=15"
tar czf $S/ui.tgz -C $R/ui/dist .
cp $R/target/x86_64-unknown-freebsd/release/opn-api $S/opn-api.new
timeout 180 sshpass -p opnsense scp $CM -P 10022 $S/opn-api.new $S/ui.tgz root@127.0.0.1:/usr/local/opn-rs/
timeout 120 sshpass -p opnsense ssh -n $CM -p 10022 root@127.0.0.1 "sh -c 'cd /usr/local/opn-rs && cp opn-api opn-api.prev && mv -f opn-api.new opn-api && chmod 755 opn-api && rm -rf ui.prev && mv ui ui.prev && mkdir ui && tar xzf ui.tgz -C ui && rm ui.tgz && sh restart-opn.sh </dev/null; cat /var/log/opn-api-restart.log'"
rm -f $S/opn-api.new $S/ui.tgz
