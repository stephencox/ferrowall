#!/bin/sh
# Checks gui_diff.sh on two small archives and a stand-in repository: a changed controller
# with a twin, a changed field type its twin names by a shorter path, an added volt without one, a removed legacy page, and an unchanged file.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

mkdir -p "$WORK/old/usr/local/opnsense/mvc/app/controllers/OPNsense/Wireguard/Api" \
  "$WORK/old/usr/local/www" "$WORK/repo/crates/ferrowall-api/src/wireguard"
cp -R "$WORK/old" "$WORK/new"
controller=usr/local/opnsense/mvc/app/controllers/OPNsense/Wireguard/Api/ClientController.php
echo old > "$WORK/old/$controller"
echo new > "$WORK/new/$controller"
echo same > "$WORK/old/usr/local/www/index.php"
echo same > "$WORK/new/usr/local/www/index.php"
echo gone > "$WORK/old/usr/local/www/status_gone.php"
mkdir -p "$WORK/new/usr/local/opnsense/mvc/app/views/OPNsense/Wireguard"
echo added > "$WORK/new/usr/local/opnsense/mvc/app/views/OPNsense/Wireguard/fresh.volt"
field=usr/local/opnsense/mvc/app/models/OPNsense/Base/FieldTypes/ContainerField.php
mkdir -p "$WORK/old/${field%/*}" "$WORK/new/${field%/*}" "$WORK/repo/crates/ferrowall-model/src/fields"
echo old > "$WORK/old/$field"
echo new > "$WORK/new/$field"
echo '//! `FieldTypes/ContainerField.php`: a node' > "$WORK/repo/crates/ferrowall-model/src/fields/container_field.rs"
echo '//! `Wireguard/Api/ClientController.php`' > "$WORK/repo/crates/ferrowall-api/src/wireguard/client.rs"
tar -czf "$WORK/old.tar.gz" -C "$WORK/old" usr
tar -czf "$WORK/new.tar.gz" -C "$WORK/new" usr

GUI_DIFF_REPO="$WORK/repo" sh "$HERE/gui_diff.sh" "$WORK/old.tar.gz" "$WORK/new.tar.gz" > "$WORK/out"
cat > "$WORK/want" <<'WANT'
M opnsense/mvc/app/controllers/OPNsense/Wireguard/Api/ClientController.php crates/ferrowall-api/src/wireguard/client.rs
M opnsense/mvc/app/models/OPNsense/Base/FieldTypes/ContainerField.php crates/ferrowall-model/src/fields/container_field.rs
A opnsense/mvc/app/views/OPNsense/Wireguard/fresh.volt not-ported
D www/status_gone.php not-ported
WANT
if ! diff -u "$WORK/want" "$WORK/out"; then
  echo "gui_diff.sh: unexpected output" >&2
  exit 1
fi
echo "gui_diff.sh: ok"
