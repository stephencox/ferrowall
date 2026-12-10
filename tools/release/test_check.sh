#!/bin/sh
# test_check.sh: check.sh on fixed tag lists (CHECK_TAGS) and a fixed verified version
# (CHECK_VERIFIED), without GitHub.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
failed=0
expect() {
	name=$1
	tags=$2
	want=$3
	printf '%s\n' "$tags" | awk '{ for (i = 1; i <= NF; i++) print $i }' | sed 's|^|0000000000000000000000000000000000000000\trefs/tags/|' > "$WORK/tags"
	got=$(CHECK_TAGS="$WORK/tags" CHECK_VERIFIED=26.7.10p1 sh "$ROOT/tools/release/check.sh")
	if [ "$got" = "$want" ]; then
		echo "ok: $name"
	else
		echo "not ok: $name: got '$got', wanted '$want'"
		failed=1
	fi
}

expect "the newest final release is compared" "26.7.8 26.7.9 26.7.10 26.7.10^{}" \
	"up to date: OPNsense 26.7.10 is verified"
expect "a newer release is reported" "26.7.9 26.7.10 26.7.11" \
	"new release: OPNsense 26.7.11 (verified: 26.7.10p1)"
expect "betas and hotfixes aren't new releases" "26.7.10 27.1.b 26.7.r1 27.1.r2 26.7.10_1" \
	"up to date: OPNsense 26.7.10 is verified"
expect "a new major is a new release" "26.7.10 27.1.b 27.1" \
	"new release: OPNsense 27.1 (verified: 26.7.10p1)"

# "unreadable tags fail"
if CHECK_TAGS="$WORK/missing" CHECK_VERIFIED=26.7.10p1 sh "$ROOT/tools/release/check.sh" > "$WORK/out" 2>&1; then
	echo "not ok: unreadable tags fail (exit 0)"
	failed=1
else
	code=$?
	if [ "$code" = 2 ]; then echo "ok: unreadable tags fail"; else
		echo "not ok: unreadable tags fail (exit $code)"
		failed=1
	fi
fi
exit "$failed"
