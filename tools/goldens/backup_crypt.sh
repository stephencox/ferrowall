#!/bin/sh
# Records what OPNsense's backup encryption makes of testdata/backup/sample.xml (a sample,
# no secrets), on the throwaway VM only (SSH on 10122), for crates/ferrowall-api/testdata/backup/:
#   php_pbkdf2.txt   OPNsense\Backup\Local::encrypt() with PASSWORD (AES-256-CBC, PBKDF2-SHA512)
#   php_md5.txt      a pre-21.7 file: `openssl enc -md md5`, armoured as 21.1 wrote it
#   openssl_salt.txt `openssl enc` as encrypt() runs it, with SALT fixed (-S), armoured
#   php_decrypted.txt Local::decrypt() of openssl_salt.txt
#   version.txt      `opnsense-version -Nv`, the Version header
#   sh tools/goldens/backup_crypt.sh
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT=$ROOT/crates/ferrowall-api/testdata/backup
PORT=10122
ssh_box() { sshpass -e ssh -n -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
PASSWORD='lab-backup-pass-1'
SALT=0123456789abcdef
guest() { ssh_box -p $PORT root@127.0.0.1 "$1"; }
guest "rm -rf /tmp/backup-crypt && mkdir /tmp/backup-crypt"
scp_box -P $PORT "$OUT/sample.xml" root@127.0.0.1:/tmp/backup-crypt/sample.xml
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
cat > "$WORK/run.sh" <<GUEST
set -e
cd /tmp/backup-crypt
printf '%s' '$PASSWORD' > pass
cat > crypt.php <<'PHP'
<?php
require_once 'script/load_phalcon.php';
\$crypter = new OPNsense\Backup\Local();
if (\$argv[1] == 'encrypt') {
    echo \$crypter->encrypt(file_get_contents(\$argv[2]), file_get_contents(\$argv[3]));
} else {
    echo \$crypter->decrypt(file_get_contents(\$argv[2]), file_get_contents(\$argv[3]));
}
PHP
armour() {
  echo '---- BEGIN config.xml ----'
  if [ -n "\${2:-}" ]; then printf '%s' "\$2"; fi
  openssl base64 -A < "\$1" | fold -w 76
  echo
  echo '---- END config.xml ----'
}
php -d include_path=/usr/local/opnsense/mvc crypt.php encrypt sample.xml pass > php_pbkdf2.txt
openssl enc -e -aes-256-cbc -md md5 -in sample.xml -out md5.bin -pass file:pass
armour md5.bin > php_md5.txt
openssl enc -e -aes-256-cbc -md sha512 -pbkdf2 -iter 100000 -S $SALT -in sample.xml -out body.bin -pass file:pass
# With -S, openssl leaves out the header it writes for a salt of its own: Salted__ and the salt.
{ printf 'Salted__'; printf '\\001\\043\\105\\147\\211\\253\\315\\357'; cat body.bin; } > salt.bin
version=\$(opnsense-version -Nv)
armour salt.bin "Version: \$version
Cipher: AES-256-CBC
PBKDF2: 100000
Hash: SHA512

" > openssl_salt.txt
php -d include_path=/usr/local/opnsense/mvc crypt.php decrypt openssl_salt.txt pass > php_decrypted.txt
printf '%s' "\$version" > version.txt
GUEST
scp_box -P $PORT "$WORK/run.sh" root@127.0.0.1:/tmp/backup-crypt/run.sh
guest "sh /tmp/backup-crypt/run.sh"
ssh_box -p $PORT root@127.0.0.1 "cd /tmp/backup-crypt && tar cf - php_pbkdf2.txt php_md5.txt openssl_salt.txt php_decrypted.txt version.txt" | tar xf - -C "$OUT"
guest "rm -rf /tmp/backup-crypt"
cmp "$OUT/php_decrypted.txt" "$OUT/sample.xml" && echo "PHP decrypts the salted file to the sample"
ls -l "$OUT"
