#!/bin/sh
# publish.sh: build/repo/ (repo.sh's signed tree) published as the one commit of
# stephencox/ferrowall-pkg's gh-pages branch, with ferrowall.pub, ferrowall.conf, an
# index.html saying how to install, and .nojekyll (Pages serves the files as they are). The
# branch is force-pushed: it holds only the current repository. Stephen approves each publish.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
HERE=$ROOT/tools/package
REMOTE=${PKG_REMOTE:-https://github.com/stephencox/ferrowall-pkg.git}
for file in "$ROOT/build/repo" "$HERE/ferrowall.pub" "$HERE/ferrowall.conf"; do
	[ -e "$file" ] || { echo "publish: no $file (make-key.sh, build.sh, repo.sh)" >&2; exit 2; }
done
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

cp -R "$ROOT"/build/repo/. "$WORK/"
cp "$HERE/ferrowall.pub" "$HERE/ferrowall.conf" "$WORK/"
touch "$WORK/.nojekyll"
cat > "$WORK/index.html" <<'HTML'
<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>ferrowall packages</title></head>
<body>
<h1>ferrowall packages</h1>
<p>The signed FreeBSD package repository for <a href="https://github.com/stephencox/ferrowall">ferrowall</a>, a web GUI for OPNsense. On the OPNsense box, as root:</p>
<pre>mkdir -p /usr/local/etc/pkg/keys
fetch -o /usr/local/etc/pkg/keys/ferrowall.pub https://stephencox.github.io/ferrowall-pkg/ferrowall.pub
fetch -o /usr/local/etc/pkg/repos/ferrowall.conf https://stephencox.github.io/ferrowall-pkg/ferrowall.conf
pkg install ferrowall
sysrc -f /etc/rc.conf.d/ferrowall ferrowall_enable=YES
configctl ferrowall start</pre>
<p>Then open <code>https://&lt;box&gt;:8443</code>. The stock GUI is untouched.</p>
</body>
</html>
HTML
git -C "$WORK" init -q -b gh-pages
git -C "$WORK" add -A
git -C "$WORK" -c user.name="Stephen Cox" -c user.email="stephencoxmail@gmail.com" commit -q -m "ferrowall package repository"
# The credential helper is a shell snippet git runs, GH_TOKEN coming from git's environment.
helper=$(cat <<'HELPER'
!f() { echo username=x-access-token; echo "password=$GH_TOKEN"; }; f
HELPER
)
GH_TOKEN=$(gh auth token -u stephencox) git -C "$WORK" -c credential.helper= \
	-c "credential.helper=$helper" \
	push -q -f "$REMOTE" gh-pages
echo "publish: $(git -C "$WORK" rev-parse --short HEAD) pushed to $REMOTE gh-pages"
