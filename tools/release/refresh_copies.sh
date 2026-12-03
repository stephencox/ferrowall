#!/bin/sh
# Refreshes the tests' copies of the box's MVC files (model definitions, forms, menus, ACLs
# under crates/ferrowall-model/testdata/models and crates/ferrowall-api/testdata/app) from an
# archive made as README.md says. Prints `updated <copy>` for each copy it replaced,
# `gone <copy>` for each the archive no longer has, and `added <copy>` for each form new in a
# module whose forms are copied (the tests read every installed form), sorted; unchanged
# copies stay as they are.
#
#   sh tools/release/refresh_copies.sh ~/vm/opn-26.7/src/gui-26.7.10.tar.gz
set -eu
REPO=${RELEASE_REPO:-$(cd "$(dirname "$0")/../.." && pwd)}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
tar -xzf "$1" -C "$WORK" usr/local/opnsense/mvc/app
APP=$WORK/usr/local/opnsense/mvc/app
cd "$REPO"
for root in crates/ferrowall-model/testdata/models crates/ferrowall-api/testdata/app; do
  [ -d "$root" ] || continue
  find "$root" -type f | while IFS= read -r copy; do
    case $root in
      */testdata/models) source=$APP/models/${copy#"$root"/} ;;
      *) source=$APP/${copy#"$root"/} ;;
    esac
    if [ ! -f "$source" ]; then
      echo "gone $copy"
    elif ! cmp -s "$source" "$copy"; then
      cp "$source" "$copy"
      echo "updated $copy"
    fi
  done
  if [ "$root" = crates/ferrowall-api/testdata/app ]; then
    find "$root/controllers" -type d -name forms | while IFS= read -r forms; do
      for source in "$APP/${forms#"$root"/}"/*.xml; do
        [ -f "$source" ] || continue
        copy=$forms/${source##*/}
        if [ ! -f "$copy" ]; then
          cp "$source" "$copy"
          echo "added $copy"
        fi
      done
    done
  fi
done | sort
