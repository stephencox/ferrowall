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
cat > "$WORK/repo/crates/ferrowall-model/src/fields/container_field.rs" <<'RS'
//! `FieldTypes/ContainerField.php`: a node
RS
cat > "$WORK/repo/crates/ferrowall-api/src/wireguard/client.rs" <<'RS'
//! `Wireguard/Api/ClientController.php`
RS
tar -czf "$WORK/old.tar.gz" -C "$WORK/old" usr
tar -czf "$WORK/new.tar.gz" -C "$WORK/new" usr

RELEASE_REPO="$WORK/repo" sh "$HERE/gui_diff.sh" "$WORK/old.tar.gz" "$WORK/new.tar.gz" > "$WORK/out"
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

# refresh_copies.sh: a copied model definition the new archive changed is replaced, an
# unchanged one kept, one the archive no longer has reported, and a form new beside the
# copied ones added.
copies="$WORK/repo/crates/ferrowall-model/testdata/models/OPNsense/Wireguard"
mkdir -p "$copies" "$WORK/new/usr/local/opnsense/mvc/app/models/OPNsense/Wireguard"
echo '<model>old</model>' > "$copies/Client.xml"
echo '<model>same</model>' > "$copies/Server.xml"
echo '<model>gone</model>' > "$copies/General.xml"
echo '<model>new</model>' > "$WORK/new/usr/local/opnsense/mvc/app/models/OPNsense/Wireguard/Client.xml"
echo '<model>same</model>' > "$WORK/new/usr/local/opnsense/mvc/app/models/OPNsense/Wireguard/Server.xml"
forms="$WORK/repo/crates/ferrowall-api/testdata/app/controllers/OPNsense/Wireguard/forms"
mkdir -p "$forms" "$WORK/new/usr/local/opnsense/mvc/app/controllers/OPNsense/Wireguard/forms"
echo '<form>same</form>' > "$forms/dialogOld.xml"
echo '<form>same</form>' > "$WORK/new/usr/local/opnsense/mvc/app/controllers/OPNsense/Wireguard/forms/dialogOld.xml"
echo '<form>added</form>' > "$WORK/new/usr/local/opnsense/mvc/app/controllers/OPNsense/Wireguard/forms/dialogNew.xml"
tar -czf "$WORK/new.tar.gz" -C "$WORK/new" usr
RELEASE_REPO="$WORK/repo" sh "$HERE/refresh_copies.sh" "$WORK/new.tar.gz" > "$WORK/out"
cat > "$WORK/want" <<'WANT'
added crates/ferrowall-api/testdata/app/controllers/OPNsense/Wireguard/forms/dialogNew.xml
gone crates/ferrowall-model/testdata/models/OPNsense/Wireguard/General.xml
updated crates/ferrowall-model/testdata/models/OPNsense/Wireguard/Client.xml
WANT
if ! diff -u "$WORK/want" "$WORK/out" || [ "$(cat "$copies/Client.xml")" != '<model>new</model>' ]; then
  echo "refresh_copies.sh: unexpected result" >&2
  exit 1
fi
echo "refresh_copies.sh: ok"
