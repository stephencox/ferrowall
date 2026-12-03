#!/bin/sh
# Lists what an OPNsense release changed in the GUI's files, each with its ferrowall twin.
# OLD and NEW are archives of a box's /usr/local/opnsense, /usr/local/www, /usr/local/etc/inc
# (and whatever else was archived), paths relative to /. One line per changed (M), added (A)
# or removed (D) file, sorted by path, its /usr/local/ prefix dropped:
#
#   M opnsense/mvc/app/controllers/OPNsense/Wireguard/Api/ClientController.php crates/ferrowall-api/src/wireguard/client.rs
#
# A twin is every ferrowall source file that names the PHP file (each one opens with its
# PHP twin's path), found by the path's tail: from the module on for the MVC tree
# (`Wireguard/Api/ClientController.php`, `Wireguard/general.volt`), from `scripts/` or
# `service/` on for configd's files, the file name for the rest. When nothing names that
# tail, its leading directories are dropped one at a time (`FieldTypes/ContainerField.php`,
# then `ContainerField.php`); a bare file name counts only if at most three files name it,
# so `Menu.php` or `index.php` alone finds nothing. Several twins are joined with commas;
# none is `not-ported`. Twins found this way are leads for a person to check, not proof.
#
#   sh tools/release/gui_diff.sh ~/vm/opn-26.7/src/gui-26.7.0.tar.gz ~/vm/opn-26.7/src/gui-26.7.10.tar.gz
set -eu
REPO=${GUI_DIFF_REPO:-$(cd "$(dirname "$0")/../.." && pwd)}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
mkdir "$WORK/old" "$WORK/new"
tar -xzf "$1" -C "$WORK/old"
tar -xzf "$2" -C "$WORK/new"

(cd "$WORK/old" && find . -type f | sort) > "$WORK/old.list"
(cd "$WORK/new" && find . -type f | sort) > "$WORK/new.list"

{
  comm -23 "$WORK/old.list" "$WORK/new.list" | sed 's/^/D /'
  comm -13 "$WORK/old.list" "$WORK/new.list" | sed 's/^/A /'
  comm -12 "$WORK/old.list" "$WORK/new.list" | while IFS= read -r path; do
    cmp -s "$WORK/old/$path" "$WORK/new/$path" || echo "M $path"
  done
} | sed 's| \./usr/local/| |; s| \./| |' | sort -k2 > "$WORK/changes"

# The tail of a path that its twin's opening comment names.
tail_of() {
  case $1 in
    */mvc/app/*/OPNsense/*) echo "${1#*/OPNsense/}" ;;
    */scripts/*) echo "scripts/${1#*/scripts/}" ;;
    */service/*) echo "service/${1#*/service/}" ;;
    *) basename "$1" ;;
  esac
}

naming() {
  (cd "$REPO" && grep -rlF --exclude='*.test.ts' --exclude='*.test.tsx' -- "$1" \
    crates/*/src ui/src port 2>/dev/null | sort) || true
}

while read -r status path; do
  key=$(tail_of "$path")
  twins=$(naming "$key")
  while [ -z "$twins" ] && [ "${key#*/}" != "$key" ]; do
    key=${key#*/}
    twins=$(naming "$key")
    case $key in
      */*) ;;
      *) [ "$(printf '%s\n' "$twins" | grep -c .)" -le 3 ] || twins= ;;
    esac
  done
  twins=$(printf '%s\n' "$twins" | paste -sd, -)
  echo "$status $path ${twins:-not-ported}"
done < "$WORK/changes"
