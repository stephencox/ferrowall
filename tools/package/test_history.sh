#!/bin/sh
# test_history.sh: the whole history (every branch) holds no secret, before the repo goes
# public. It never prints a value, only where one was found:
#   - no GitHub, Slack, AWS or Anthropic token pattern;
#   - every file that ever held a PRIVATE KEY block is listed in known-test-keys.txt, with
#     why it is a placeholder or a lab-only key;
#   - nothing from the lab's unmasked secrets (LAB_DIR, ~/vm/opn-26.7: *.secrets, and the
#     private keys, pre-shared keys, passwords and secrets in *.private.xml) is in it, but the
#     lab defaults the repo already publishes. Skipped, and said so, where LAB_DIR doesn't exist.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
LAB_DIR=${LAB_DIR:-$HOME/vm/opn-26.7}
KNOWN=$ROOT/tools/package/known-test-keys.txt
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
git -C "$ROOT" log -p --all --format='commit %H' > "$WORK/history"
failed=0
check() {
	if [ "$2" = 1 ]; then echo "ok: $1"; else echo "not ok: $1" && failed=1; fi
}

# "no token in the history"
hits=$(grep -c -E '(ghp_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{20,}|gho_[A-Za-z0-9]{36}|xox[baprs]-[A-Za-z0-9-]{10,}|AKIA[0-9A-Z]{16}|sk-ant-[A-Za-z0-9_-]{20,})' "$WORK/history" || true)
[ "$hits" = 0 ] && r=1 || r=0
check "no token in the history ($hits lines)" "$r"

# "every private key is a known test key"
awk '/^diff --git / { file = $4; sub(/^b\//, "", file) } /^\+.*-----BEGIN [A-Z ]*PRIVATE KEY-----/ { print file }' "$WORK/history" | sort -u > "$WORK/keyfiles"
r=1
while IFS= read -r file; do
	grep -v '^#' "$KNOWN" 2>/dev/null | cut -f1 | grep -q -x -F "$file" || { r=0; echo "  not listed: $file"; }
done < "$WORK/keyfiles"
check "every private key is a known test key ($(wc -l < "$WORK/keyfiles") files)" $r

# "no lab secret in the history"
if [ -d "$LAB_DIR" ]; then
	for file in "$LAB_DIR"/*.secrets; do
		[ -f "$file" ] || continue
		base=$(basename "$file")
		tr ' =:\t' '[\n*4]' < "$file" | awk -v f="$base" 'length($0) >= 12 { print f "\t" $0 }'
	done > "$WORK/values"
	# The private XMLs' secret elements only (certificates and public keys may be public):
	# private keys, pre-shared and static keys, passwords and secrets.
	for file in "$LAB_DIR"/*.private.xml; do
		[ -f "$file" ] || continue
		base=$(basename "$file")
		tr -d '\n' < "$file" |
			grep -o -E '<(prv|privkey|privateKey|tls|psk|pre-shared-key|presharedkey|secret|password|passwd)>[^<]{12,}</' |
			sed -E 's/^<[^>]*>//; s/<\/$//' | awk -v f="$base" '{ print f "\t" $0 }'
	done >> "$WORK/values"
	r=1
	count=0
	while IFS="$(printf '\t')" read -r file value; do
		count=$((count + 1))
		# The lab defaults the repo publishes: OpenDNS's lab password, WireGuard's all-zero
		# test key (tools/goldens/wireguard_lab.public).
		case $value in lab-opendns-pass | AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=) continue ;; esac
		grep -q -F -- "$value" "$WORK/history" && { r=0; echo "  a value from $file is in the history"; }
	done < "$WORK/values"
	check "no lab secret in the history ($count values)" $r
else
	echo "ok: no lab secret in the history (skipped: no $LAB_DIR)"
fi

exit "$failed"
