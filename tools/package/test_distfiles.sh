#!/bin/sh
# test_distfiles.sh: distfiles.sh checked without a VM, on a local tag made at HEAD and
# deleted after: two runs give the same files, the source distfile is the tag's tree, the UI
# distfile holds the built UI, and an unknown tag is refused.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
TAG=v0.0.0-distfiles-test
WORK=$(mktemp -d)
cleanup() {
	git -C "$ROOT" tag -d "$TAG" >/dev/null 2>&1 || true
	rm -rf "$WORK"
}
trap cleanup EXIT
git -C "$ROOT" tag "$TAG" HEAD
failed=0
check() {
	if [ "$2" = 1 ]; then echo "ok: $1"; else echo "not ok: $1" && failed=1; fi
}
SRC=ferrowall-0.0.0-distfiles-test.tar.gz
UI=ferrowall-ui-0.0.0-distfiles-test.tar.gz

sh "$ROOT/tools/package/distfiles.sh" "$TAG" "$WORK/one" > "$WORK/one.out" 2>"$WORK/one.err" || true
sh "$ROOT/tools/package/distfiles.sh" "$TAG" "$WORK/two" > "$WORK/two.out" 2>"$WORK/two.err" || true

# "the distfiles are reproducible"
r=0
if [ -f "$WORK/one/$SRC" ] && [ -f "$WORK/one/$UI" ]; then
	a=$(cd "$WORK/one" && sha256sum "$SRC" "$UI")
	b=$(cd "$WORK/two" && sha256sum "$SRC" "$UI" 2>/dev/null || true)
	[ "$a" = "$b" ] && grep -q "^SHA256 ($SRC) = " "$WORK/one.out" && grep -q "^SHA256 ($UI) = " "$WORK/one.out" && r=1
fi
check "the distfiles are reproducible" $r

# "the source distfile is the tag"
r=0
if [ -f "$WORK/one/$SRC" ]; then
	tar -tzf "$WORK/one/$SRC" | grep -v '/$' | sort > "$WORK/listed"
	git -C "$ROOT" ls-tree -r --name-only "$TAG" | sed 's|^|ferrowall-0.0.0-distfiles-test/|' | sort > "$WORK/tree"
	cmp -s "$WORK/listed" "$WORK/tree" && r=1
fi
check "the source distfile is the tag" $r

# "the UI distfile holds the built UI"
r=0
if [ -f "$WORK/one/$UI" ]; then
	tar -tzf "$WORK/one/$UI" > "$WORK/ui"
	grep -q -x 'ferrowall-ui-0.0.0-distfiles-test/index.html' "$WORK/ui" &&
		grep -q '^ferrowall-ui-0.0.0-distfiles-test/assets/.*\.js$' "$WORK/ui" && r=1
fi
check "the UI distfile holds the built UI" $r

# "an unknown tag is refused"
code=0
sh "$ROOT/tools/package/distfiles.sh" v9.9.9-no-such-tag "$WORK/none" > /dev/null 2>&1 || code=$?
[ "$code" = 2 ] && r=1 || r=0
check "an unknown tag is refused (exit $code)" $r

[ "$failed" = 0 ] || exit "$failed"
