#!/bin/sh
# archive.sh <name>: what the throwaway's GUI is made of (tools/release/README.md step 1), as
# gui-<name>.tar.gz, and its package list, as pkg-<name>.txt, in the current directory.
set -eu
NAME=${1:?usage: archive.sh <name>}
PORT=${SSH_PORT:-10122}
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
box() { echo "$1" | ssh_box -p "$PORT" root@127.0.0.1 sh; }
box 'cd / && ls -d usr/local/opnsense usr/local/www usr/local/etc/inc usr/local/etc/config.xml.sample usr/local/share/locale/de_DE usr/local/etc/rc.d 2>/dev/null | xargs tar -cf -' |
	gzip > "gui-$NAME.tar.gz"
box 'pkg info' > "pkg-$NAME.txt"
echo "archived gui-$NAME.tar.gz and pkg-$NAME.txt"
