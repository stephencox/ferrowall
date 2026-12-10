#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): the Power lab, files the
# system status classes (OPNsense\System\Status\*) read; no config section:
#   - /tmp/rules.error, a pf load error (with <, > and & on purpose): Firewall, ERROR,
#     dismissable, location /ui/diagnostics/log/core/firewall;
#   - /var/crash/textdump.lab, empty: Crash Reporter, WARNING (no PHP error log), dismissable;
#   - /usr/local/etc/unbound.opnsense.d/lab-override.conf: the Unbound "Configuration
#     override" banner, NOTICE, persistent, scoped to /ui/unbound/*.
# Their mtimes are fixed (touch -t), so each answer's timestamp is the same on every run.
# A filter reload rewrites /tmp/rules.error, so rerecord.sh runs `lab` again before the
# power_system_ prefix. `scratch.sh reset` undoes all of it.
#   sh tools/goldens/power_seed.sh lab
set -eu
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"

case "${1:-lab}" in
  lab)
    ssh_box -p $PORT root@127.0.0.1 sh <<'GUEST'
set -eu
printf '%s\n' 'There were error(s) loading the rules: /tmp/rules.debug:12: syntax error - The line in question reads [12]: lab rule <one> & two' > /tmp/rules.error
touch -t 202601010000 /tmp/rules.error
mkdir -p /var/crash
: > /var/crash/textdump.lab
touch -t 202611010000 /var/crash/textdump.lab
printf '# lab override\n' > /usr/local/etc/unbound.opnsense.d/lab-override.conf
GUEST
    ;;
  *) echo "usage: power_seed.sh lab" >&2; exit 2 ;;
esac
