#!/bin/sh
# test_notes.sh: notes.sh prints one release's section of CHANGELOG.md:
#   - the summary and body of the version asked for, with no heading, no other section's text
#     and no trailing blank lines;
#   - the last section prints through the end of the file;
#   - an unknown version and no argument both exit 2;
#   - against the real file, 0.4.0 after its summary is the v0.4.0 GitHub release's body. Skipped, and said so,
#     where gh has no stephencox token.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
NOTES=$ROOT/tools/package/notes.sh
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
failed=0
check() {
	if [ "$2" = 1 ]; then echo "ok: $1"; else echo "not ok: $1" && failed=1; fi
}

cat > "$WORK/CHANGELOG.md" <<'FIXTURE'
What changed in each release.

## 1.0.1 (2026-03-03)

_Patch._

Patch body.

## 1.0 (2026-02-02)

_Release._

First paragraph.

## Not a release heading

- an item
  wrapped

Last paragraph.


## 0.9 (2026-01-01)

_Early._

Early body.

FIXTURE

want=$(printf '%s\n' '_Release._' '' 'First paragraph.' '' '## Not a release heading' '' '- an item' '  wrapped' '' 'Last paragraph.')
got=$(CHANGELOG=$WORK/CHANGELOG.md sh "$NOTES" 1.0 2>/dev/null || true)
[ "$got" = "$want" ] && r=1 || r=0
check "1.0 prints its summary and body, and not 1.0.1's or the heading" "$r"

CHANGELOG=$WORK/CHANGELOG.md sh "$NOTES" 1.0 2>/dev/null > "$WORK/out" || true
[ -n "$(tail -n 1 "$WORK/out")" ] && r=1 || r=0
check "1.0 has no trailing blank line" "$r"

want=$(printf '%s\n' '_Early._' '' 'Early body.')
got=$(CHANGELOG=$WORK/CHANGELOG.md sh "$NOTES" 0.9 2>/dev/null || true)
[ "$got" = "$want" ] && r=1 || r=0
check "0.9, the last section, prints through the end of the file" "$r"

rc=0
CHANGELOG=$WORK/CHANGELOG.md sh "$NOTES" 2.0 > "$WORK/out" 2> "$WORK/err" || rc=$?
[ "$rc" = 2 ] && [ ! -s "$WORK/out" ] && [ "$(cat "$WORK/err")" = "notes: no 2.0 in CHANGELOG.md" ] && r=1 || r=0
check "an unknown version exits 2 and says so" "$r"

rc=0
CHANGELOG=$WORK/CHANGELOG.md sh "$NOTES" > "$WORK/out" 2> "$WORK/err" || rc=$?
[ "$rc" = 2 ] && grep -q -i usage "$WORK/err" && r=1 || r=0
check "no argument exits 2 with usage" "$r"

if token=$(gh auth token -u stephencox 2>/dev/null) && [ -n "$token" ] &&
	body=$(GH_TOKEN=$token gh release view v0.4.0 -R stephencox/ferrowall --json body --jq .body 2>/dev/null); then
	# The release's body is the section after its summary line (the release notes didn't have one).
	got=$(sh "$NOTES" 0.4.0 2>/dev/null | tail -n +3 || true)
	[ "$got" = "$body" ] && r=1 || r=0
	check "0.4.0 is the v0.4.0 GitHub release's body" "$r"
else
	echo "ok: 0.4.0 is the v0.4.0 GitHub release's body (skipped: no stephencox token for gh)"
fi

exit "$failed"
