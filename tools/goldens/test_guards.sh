#!/bin/sh
# record.sh's no_keys, on files made here: it deletes one holding a WireGuard-form key the
# public list doesn't list, or a secret either lab's secrets file lists, and keeps one
# holding only the masks, listed public keys or the all-zero test key.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
printf 'lab-secret-one\nlab-secret-two\n' >"$WORK/secrets"
printf 'wg-secret-three\nwg/secret/four\n' >"$WORK/secrets2"
printf 'uMq+8r/suFx8ZZSFZvMJcBhqm0IXwnP3G9QVJyqXBFM=\nAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\n' >"$WORK/public"
export LAB_SECRETS="$WORK/secrets $WORK/secrets2"
export WIREGUARD_PUBLIC="$WORK/public"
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
expect yes '<pubkey>uMq+8r/suFx8ZZSFZvMJcBhqm0IXwnP3G9QVJyqXBFM=</pubkey>' "a listed public key"
expect yes '{"psk":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="}' "the all-zero test key"
expect no '<pubkey>uMq+8r/suFx8ZZSFZvMJcBhqm0IXwnP3G9QVJyqXBFM=</pubkey><privkey>yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=</privkey>' "an unlisted key beside a listed one"
expect no '<psk>wg-secret-three</psk>' "a secret from the second secrets file"
expect no '{"privkey":"yAnz5TF+lXXJte14tji3zlMNq+hd2rYU\/gJBgB3fBmk="}' "an unlisted key JSON-escaped"
expect no '{"psk":"wg\/secret\/four"}' "a listed secret JSON-escaped"
expect yes '{"pubkey":"uMq+8r\/suFx8ZZSFZvMJcBhqm0IXwnP3G9QVJyqXBFM="}' "a listed public key JSON-escaped"
expect no '{"body":"PrivateKey = x\nyAnz5TF+lXXJte14tji3zlMNq+hd2rYU\/gJBgB3fBmk="}' "an unlisted key after an escaped newline"
expect no '{"body":"a\tyAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk="}' "an unlisted key after an escaped tab"
expect yes '{"body":"PublicKey = x\nuMq+8r\/suFx8ZZSFZvMJcBhqm0IXwnP3G9QVJyqXBFM="}' "a listed key after an escaped newline"
# A certificate's last base64 line (ending "==") is no key, raw or after an escaped newline;
# a key ends in exactly one "=".
expect yes '{"crt":"-----BEGIN CERTIFICATE-----\nAiAU\nn9lAeBuL5telaSqMx4zl3EB5joVJToAWoFnSp3NCEg==\n-----END CERTIFICATE-----"}' "a certificate line ending =="
expect no '{"key":"x\nyAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\n"}' "an unlisted key before an escaped newline"
# A key one character after another (the separator isn't consumed by the first match).
expect no '{"body":"PublicKey = uMq+8r\/suFx8ZZSFZvMJcBhqm0IXwnP3G9QVJyqXBFM=\nyAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk="}' "an unlisted key one escaped newline after a listed one"
expect no 'uMq+8r/suFx8ZZSFZvMJcBhqm0IXwnP3G9QVJyqXBFM= yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=' "an unlisted key one space after a listed one"
[ "$fails" -eq 0 ]
