#!/bin/sh
# distfiles.sh <tag> <outdir>: the port's two distfiles for a tag, made reproducibly so that
# port/distinfo holds before and after they are published:
#   ferrowall-<v>.tar.gz     git archive of the tag;
#   ferrowall-ui-<v>.tar.gz  ui/dist built from the tag (in a temporary worktree whose
#                            ui/node_modules is this checkout's), packed in name order with
#                            the tag's commit time, owner root.
# <v> is the tag without its leading `v`. Prints a `SHA256 (<file>) = <hex>` line for each, as
# distinfo spells it. Exits 2 for a tag that doesn't exist, or whose ui/package-lock.json
# differs from this checkout's (its node_modules wouldn't be the tag's).
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
TAG=${1:-}
OUT=${2:-}
if [ -z "$TAG" ] || [ -z "$OUT" ]; then
	echo "usage: distfiles.sh <tag> <outdir>" >&2
	exit 2
fi
if ! git -C "$ROOT" rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
	echo "distfiles: no tag $TAG" >&2
	exit 2
fi
if ! git -C "$ROOT" show "$TAG:ui/package-lock.json" | cmp -s - "$ROOT/ui/package-lock.json"; then
	echo "distfiles: $TAG's ui/package-lock.json isn't this checkout's; its node_modules wouldn't match" >&2
	exit 2
fi
VERSION=${TAG#v}
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
WORK=$(mktemp -d)
cleanup() {
	git -C "$ROOT" worktree remove --force "$WORK/tree" >/dev/null 2>&1 || true
	rm -rf "$WORK"
}
trap cleanup EXIT

SRC=ferrowall-$VERSION.tar.gz
git -C "$ROOT" archive --format=tar --prefix="ferrowall-$VERSION/" "$TAG" | gzip -n -9 > "$OUT/$SRC"

UI=ferrowall-ui-$VERSION.tar.gz
git -C "$ROOT" worktree add --detach "$WORK/tree" "$TAG" >/dev/null 2>&1
ln -s "$ROOT/ui/node_modules" "$WORK/tree/ui/node_modules"
(cd "$WORK/tree/ui" && npm run --silent build) > "$WORK/build.log" 2>&1 || {
	tail -20 "$WORK/build.log" >&2
	exit 1
}
mtime=$(git -C "$ROOT" log -1 --format=%ct "$TAG")
tar -C "$WORK/tree/ui/dist" --sort=name --mtime="@$mtime" --owner=0 --group=0 --numeric-owner \
	--transform "s|^\\.|ferrowall-ui-$VERSION|" -cf - . | gzip -n -9 > "$OUT/$UI"

for file in "$SRC" "$UI"; do
	echo "SHA256 ($file) = $(sha256sum "$OUT/$file" | cut -d' ' -f1)"
done
