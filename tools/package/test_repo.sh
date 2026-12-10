#!/bin/sh
# test_repo.sh: the signed repository (repo.sh's build/repo/) on the throwaway VM, reset and
# started, from a file:// copy, with ferrowall.conf whose url alone is changed and
# ferrowall.pub: pkg installs from it, and refuses a copy with one byte of its catalog
# changed and a copy signed with another key (a test key made on the throwaway, deleted
# after). One `ok:` or `not ok:` line per check; exit 1 when any failed.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
HERE=$ROOT/tools/package
PORT=${SSH_PORT:-10122}
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
for file in "$ROOT/build/repo" "$HERE/ferrowall.conf" "$HERE/ferrowall.pub"; do
	[ -e "$file" ] || { echo "test_repo: no $file (make-key.sh, build.sh, repo.sh)" >&2; exit 2; }
done

failed=0
check() {
	if [ "$2" = 1 ]; then echo "ok: $1"; else echo "not ok: $1" && failed=1; fi
}
box() { echo "$1" | ssh_box -p "$PORT" root@127.0.0.1 sh; }
put() { scp_box -P "$PORT" "$1" "root@127.0.0.1:$2"; }
# The words of $1, one a line.
words() { printf '%s\n' "$1" | awk '{ for (i = 1; i <= NF; i++) print $i }'; }
# ferrowall.conf with its url pointing at a file:// tree on the box ($1), into repos dir $2.
conf() {
	sed "s|https://stephencox.github.io/ferrowall-pkg/|file://$1/|" "$HERE/ferrowall.conf" > "$WORK/ferrowall.conf"
	box "mkdir -p $2"
	put "$WORK/ferrowall.conf" "$2/ferrowall.conf"
}

# Whether pkg takes the repository that repos dir $1 names: pkg exits 0 and says "up to date"
# even when it refuses a catalog's signature, so it's whether the catalog it kept (none
# cached before) lists ferrowall.
accepts() {
	box "rm -rf /var/db/pkg/repos/ferrowall; pkg -R $1 update -f -r ferrowall >/dev/null 2>&1; pkg -R $1 rquery -r ferrowall %n" 2>/dev/null | grep -q -x ferrowall
}

box true 2>/dev/null || { echo "test_repo: the throwaway doesn't answer on SSH port $PORT" >&2; exit 2; }
tar -C "$ROOT/build" -czf "$WORK/repo.tgz" repo
put "$WORK/repo.tgz" /root/repo.tgz
box 'rm -rf /root/repo && tar -C /root -xzf /root/repo.tgz && mkdir -p /usr/local/etc/pkg/keys'
put "$HERE/ferrowall.pub" /usr/local/etc/pkg/keys/ferrowall.pub
conf /root/repo /usr/local/etc/pkg/repos

# "pkg installs from the signed repository"
r=0
if accepts /usr/local/etc/pkg/repos && box 'pkg install -y -U -r ferrowall ferrowall' > "$WORK/install.log" 2>&1; then
	version=$(box '/usr/local/ferrowall/bin/ferrowall --version' 2>/dev/null || true)
	[ -n "$version" ] && r=1
fi
check "pkg installs from the signed repository (${version:-not installed})" $r
[ "$r" = 1 ] || sed 's/^/  /' "$WORK/install.log"

# "pkg refuses a tampered or foreign-signed repository"
# Each catalog the repository has, one byte changed in the middle.
cat > "$WORK/flip.sh" <<'FLIP'
f=$1
n=$(($(stat -f %z "$f") / 2))
b=$(dd if="$f" bs=1 skip=$n count=1 2>/dev/null | od -An -tu1 | tr -d ' ')
printf "\\$(printf %o $(((b + 1) % 256)))" | dd of="$f" bs=1 seek=$n conv=notrunc 2>/dev/null
FLIP
put "$WORK/flip.sh" /root/flip.sh
r=1
catalogs=$(box 'cd /root/repo/*/latest && ls packagesite.pkg data.pkg 2>/dev/null' || true)
[ -n "$catalogs" ] || { r=0; echo "  no catalog in the repository"; }
for catalog in $catalogs; do
	# A copy with only this catalog, so pkg reads it (pkg 2 reads data.pkg, and
	# packagesite.pkg when data.pkg is missing): taken intact, refused with a byte changed.
	copy=/root/only-${catalog%.pkg}
	others=$(words "$catalogs" | grep -v -x "$catalog" | sed "s|^|$copy/*/latest/|" | tr '\n' ' ')
	box "rm -rf $copy && cp -R /root/repo $copy && rm -f $others"
	conf "$copy" "$copy.repos"
	accepts "$copy.repos" || { r=0; echo "  pkg didn't read an intact $catalog alone"; }
	box "sh /root/flip.sh $copy/*/latest/$catalog"
	if accepts "$copy.repos"; then
		r=0
		echo "  a changed $catalog was accepted"
	fi
done
# A copy signed with a test key made here and deleted after.
box 'rm -rf /root/foreign && cp -R /root/repo /root/foreign && (umask 077; openssl genrsa -out /root/foreign.key 2048 2>/dev/null) && pkg repo -q /root/foreign/*/latest /root/foreign.key >/dev/null; rm -f /root/foreign.key'
conf /root/foreign /root/foreign.repos
if accepts /root/foreign.repos; then
	r=0
	echo "  a copy signed with another key was accepted"
fi
check "pkg refuses a tampered or foreign-signed repository (catalogs: $(words "$catalogs" | paste -s -d ' ' -))" $r

box 'pkg delete -y ferrowall >/dev/null 2>&1; rm -rf /var/db/pkg/repos/ferrowall /root/repo /root/repo.tgz /root/only-* /root/foreign /root/foreign.repos /root/foreign.key /root/flip.sh /usr/local/etc/pkg/repos/ferrowall.conf /usr/local/etc/pkg/keys/ferrowall.pub; true'
exit "$failed"
