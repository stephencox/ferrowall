#!/bin/sh
# record.sh's no_keys, on files made here: it deletes one holding a WireGuard-form key or a
# listed lab secret, and keeps one holding only the masks.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
printf 'lab-secret-one\nlab-secret-two\n' >"$WORK/secrets"
export LAB_SECRETS="$WORK/secrets"
fails=0
expect() {
  printf '%s\n' "$2" >"$WORK/file"
  if sh "$ROOT/tools/goldens/record.sh" no_keys "$WORK/file" 2>/dev/null; then kept=yes; else kept=no; fi
  if [ "$kept" = "$1" ] && { [ "$1" = no ] || [ -f "$WORK/file" ]; } && { [ "$1" = yes ] || [ ! -f "$WORK/file" ]; }; then
    echo "ok: kept=$1: $3"
  else
    echo "FAIL: expected kept=$1: $3" >&2
    fails=$((fails + 1))
  fi
}
expect yes '{"Key":"masked-psk","privateKey":"masked-key"}' "masks only"
expect no '{"pubkey":"yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk="}' "a WireGuard-form key"
expect no '<Key>lab-secret-two</Key>' "a listed lab secret"
expect no 'secret = lab-secret-one' "a listed secret in swanctl.conf"
expect yes 'aGVsbG8gd29ybGQ=' "short base64"
[ "$fails" -eq 0 ]
