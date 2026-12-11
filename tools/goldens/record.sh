#!/bin/sh
# Records golden files for crates/ferrowall-model/testdata from OPNsense's own PHP classes,
# on the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122). It overwrites that
# VM's /conf/config.xml; `scratch.sh reset` puts it back.
#   sh tools/goldens/record.sh xml
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
TESTDATA=$ROOT/crates/ferrowall-model/testdata
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"

guest() {
  ssh_box -p $PORT root@127.0.0.1 sh
}

to_guest() {
  scp_box -P $PORT "$1" "root@127.0.0.1:$2" >/dev/null
}

from_guest() {
  scp_box -P $PORT "root@127.0.0.1:$1" "$2" >/dev/null
  no_keys "$2"
}

# The VM's config holds the lab's private keys; nothing recorded may. A file that holds one
# (as PEM, or base64 as config.xml stores it, or an OpenVPN static key's hex lines, as they
# are or escaped in JSON), a WireGuard-form key (44 base64 characters ending in `=`) that
# WIREGUARD_PUBLIC doesn't list (the WireGuard lab's public keys and the all-zero test key),
# or any secret listed in a lab's secrets file (one per line) is deleted and recording stops.
# LAB_SECRETS names those files, space-separated (the tests point both elsewhere).
LAB_SECRETS=${LAB_SECRETS:-$HOME/vm/opn-26.7/ipsec_lab.secrets $HOME/vm/opn-26.7/wireguard_lab.secrets $HOME/vm/opn-26.7/unbound_lab.secrets $HOME/vm/opn-26.7/dhcp_lab.secrets $HOME/vm/opn-26.7/services3_lab.secrets}
WIREGUARD_PUBLIC=${WIREGUARD_PUBLIC:-$ROOT/tools/goldens/wireguard_lab.public}
no_keys() {
  if grep -qE 'PRIVATE KEY|LS0tLS1CRUdJTiBQUklWQVRFIEtFWS|LS0tLS1CRUdJTiBSU0EgUFJJVkFURSBLRVk|LS0tLS1CRUdJTiBFQyBQUklWQVRFIEtFWS|LS0tLS1CRUdJTiBPUEVOU1NIIFBSSVZBVEUgS0VZ|LS0tLS1CRUdJTiBFTkNSWVBURUQgUFJJVkFURSBLRVk|[0-9a-f]{32}(\\r)?\\n[0-9a-f]{32}' "$1" \
    || grep -qPz '[0-9a-f]{32}\r?\n[0-9a-f]{32}' "$1" \
    || unlisted_wireguard_key "$1" \
    || listed_secret "$1"; then
    rm -f "$1"
    echo "$1 held a private key or a lab secret; deleted" >&2
    exit 1
  fi
}

# $1 as it is, then as JSON's escapes read: `\/` as a slash (a key or secret holding a `/`
# is written escaped in an answer), and `\n`, `\t`, `\r` as a space (a key starting a line of
# multi-line text follows one).
both_forms() {
  cat "$1"
  sed 's|\\/|/|g; s|\\[ntr]| |g' "$1"
}

# Whether $1 holds a WireGuard-form key that WIREGUARD_PUBLIC doesn't list: a whole base64
# run of 43 characters and exactly one "=" (a certificate's last line ends in "=="). Each
# run is taken whole, so a key right after another one is read too.
unlisted_wireguard_key() {
  both_forms "$1" \
    | grep -oE '[A-Za-z0-9+/]+=*' \
    | grep -xE '[A-Za-z0-9+/]{42}[AEIMQUYcgkosw048]=' \
    | grep -qvxFf "${WIREGUARD_PUBLIC:-/dev/null}" -
}

# Whether $1 holds a secret any of LAB_SECRETS' files lists.
listed_secret() {
  for secrets in $LAB_SECRETS; do
    if [ -s "$secrets" ] && both_forms "$1" | grep -qFf "$secrets"; then
      return 0
    fi
  done
  return 1
}

# The model recorders run against testdata/xml/lab.in.xml, the lab config with its keys
# redacted, which is also what the tests load. Put first in a guest session, this installs
# it and puts the VM's own config back when the session ends.
LAB_CONFIG='cp /conf/config.xml /tmp/golden-saved.xml
trap "cp /tmp/golden-saved.xml /conf/config.xml" EXIT
cp /tmp/golden-lab.xml /conf/config.xml'

lab_to_guest() {
  to_guest "$TESTDATA/xml/lab.in.xml" /tmp/golden-lab.xml
}

# Each input becomes /conf/config.xml and is printed back by Config::__toString(), the way
# every save writes the file. The VM's own config is put back in the same session: sshd
# authenticates root against config.xml, so an input without that user would lock us out.
record_xml() {
  for input in "$TESTDATA"/xml/*.in.xml; do
    name=$(basename "$input" .in.xml)
    to_guest "$input" /tmp/golden-in.xml
    guest <<'EOF'
cp /conf/config.xml /tmp/golden-saved.xml
trap 'cp /tmp/golden-saved.xml /conf/config.xml' EXIT
cp /tmp/golden-in.xml /conf/config.xml
php -r 'require_once "/usr/local/opnsense/mvc/script/load_phalcon.php";
  echo (string)OPNsense\Core\Config::getInstance();' > /tmp/golden-out.xml
EOF
    from_guest /tmp/golden-out.xml "$TESTDATA/xml/$name.php.xml"
    echo "xml/$name.php.xml"
  done
  # U+FFFE and U+FFFF, which XML can't hold, in a text and an attribute set through
  # SimpleXML as a model save sets them, on the factory config.
  to_guest "$TESTDATA/xml/factory.in.xml" /tmp/golden-in.xml
  guest <<'EOF'
cp /conf/config.xml /tmp/golden-saved.xml
trap 'cp /tmp/golden-saved.xml /conf/config.xml' EXIT
cp /tmp/golden-in.xml /conf/config.xml
php -r 'require_once "/usr/local/opnsense/mvc/script/load_phalcon.php";
  $node = OPNsense\Core\Config::getInstance()->object()->addChild("nonchars");
  $node[0] = "a\u{FFFE}b\u{FFFF}c";
  $node["value"] = "x\u{FFFF}y";
  echo (string)OPNsense\Core\Config::getInstance();' > /tmp/golden-out.xml
EOF
  from_guest /tmp/golden-out.xml "$TESTDATA/xml/nonchars.php.xml"
  echo "xml/nonchars.php.xml"
}

# Each case builds a one-off model from OPNsense's own BaseModel; see fields.php.
record_fields() {
  for language in '' de_DE; do
    to_guest "$ROOT/tools/goldens/fields.php" /tmp/golden-fields.php
    to_guest "$TESTDATA/goldens/fields.cases.json" /tmp/golden-cases.json
    lab_to_guest
    count=$(python3 -c "import json, sys; print(len(json.load(open(sys.argv[1]))))" "$TESTDATA/goldens/fields.cases.json")
    guest <<EOF
$LAB_CONFIG
cd /tmp && rm -f golden-out.json golden-lines.json
n=0
while [ \$n -lt $count ]; do php golden-fields.php golden-cases.json \$n $language >> golden-lines.json; n=\$((n + 1)); done
{ echo '['; sed '\$!s/\$/,/' golden-lines.json; echo ']'; } > golden-out.json
rm golden-lines.json
EOF
    from_guest /tmp/golden-out.json "$TESTDATA/goldens/fields${language:+.$language}.php.json"
    echo "goldens/fields${language:+.$language}.php.json"
  done
}

# Each case validates a one-off model with OPNsense's own BaseModel; see validate.php.
record_validate() {
  for language in '' de_DE; do
    to_guest "$ROOT/tools/goldens/validate.php" /tmp/golden-validate.php
    to_guest "$TESTDATA/goldens/validate.cases.json" /tmp/golden-validate-cases.json
    lab_to_guest
    count=$(python3 -c "import json, sys; print(len(json.load(open(sys.argv[1]))))" "$TESTDATA/goldens/validate.cases.json")
    guest <<EOF
$LAB_CONFIG
cd /tmp && rm -f golden-out.json golden-lines.json
n=0
while [ \$n -lt $count ]; do php golden-validate.php golden-validate-cases.json \$n $language >> golden-lines.json; n=\$((n + 1)); done
{ echo '['; sed '\$!s/\$/,/' golden-lines.json; echo ']'; } > golden-out.json
rm golden-lines.json
EOF
    from_guest /tmp/golden-out.json "$TESTDATA/goldens/validate${language:+.$language}.php.json"
    echo "goldens/validate${language:+.$language}.php.json"
  done
}

# What configd answers for every action the field cases and the core models ask for, for
# the tests' Backend.
record_configd() {
  actions=$(python3 - "$TESTDATA/models" <<'PY'
import pathlib, re, sys
# Besides the models' option lists, the actions the area controllers read.
found = {"configd actions json", "system list shells", "syslog stats", "syslog status",
         "system sysctl gather", "system sysctl defaults", "openssh query", "system ssl ciphers",
         # Interfaces' DeviceField, VlanInterfaceField, LaggInterfaceField and InterfaceField.
         "interface list assign-opts", "interface list ifconfig",
         # NetworkInterface's MediaTypesField (26.7.10).
         "interface list media-opts",
         # Firewall's AliasField (each alias's table size and counters).
         "filter diag table_size",
         # IPsec's VTIField (the legacy VTIs, static items).
         "ipsec list legacy_vti",
         # IDS's PolicyContentField (the installed rules' metadata).
         "ids list rulemetadata"}
for path in pathlib.Path(sys.argv[1]).rglob("*.xml"):
    found.update(a.strip() for a in re.findall(r"<ConfigdPopulateAct>([^<]+)<", path.read_text()))
print("\n".join(sorted(found)))
PY
)
  echo "$actions" | while read -r action; do
    file=$(echo "$action" | tr ' ' '_').json
    echo "configctl -- $action" | guest > "$TESTDATA/configd/$file"
    no_keys "$TESTDATA/configd/$file"
    echo "configd/$file"
  done
  trim_sysctl_gather
  record_script_actions
}

# The actions configd runs as `type:script`, which it answers with `OK` when the script
# succeeds: the tests' configd answers these so (a service's start, stop, reload).
record_script_actions() {
  guest > "$TESTDATA/configd/script_actions.json" <<'GUEST'
python3 - <<'PY'
import configparser, glob, json, os
found = []
for path in sorted(glob.glob('/usr/local/opnsense/service/conf/actions.d/actions_*.conf')):
    topic = os.path.basename(path)[len('actions_'):-len('.conf')]
    parser = configparser.RawConfigParser()
    parser.read(path)
    for section in parser.sections():
        if parser.get(section, 'type', fallback='').strip() == 'script':
            found.append(topic + ' ' + section.replace('.', ' '))
print(json.dumps(sorted(found), indent=1))
PY
GUEST
  no_keys "$TESTDATA/configd/script_actions.json"
  echo "configd/script_actions.json"
}

# `system sysctl gather` lists every sysctl (over a megabyte). TunableField reads it only for
# the tunables it shows: those `system sysctl defaults` names, and the one the HTTP cases add.
trim_sysctl_gather() {
  python3 - "$TESTDATA/configd" <<'PY'
import json, pathlib, sys
configd = pathlib.Path(sys.argv[1])
keep = set(json.loads((configd / "system_sysctl_defaults.json").read_text())) | {"net.inet.ip.portrange.first"}
gather = configd / "system_sysctl_gather.json"
found = json.loads(gather.read_text())
gather.write_text(json.dumps({k: v for k, v in found.items() if k in keep}) + "\n")
PY
}

# Every core model through its own PHP class; see models.php.
record_models() {
  to_guest "$ROOT/tools/goldens/models.php" /tmp/golden-models.php
  # The table counters the replays answer with (see models.php); record.sh configd first.
  to_guest "$TESTDATA/configd/filter_diag_table_size.json" /tmp/golden-table-size.json
  lab_to_guest
  classes=$(cd "$TESTDATA/models" && grep -rl '<mount>' --include='*.xml' OPNsense | sort | sed 's/\.xml$//; s|/|\\|g')
  echo "$classes" | guest_script_models > "$TESTDATA/goldens/models.php.json"
  no_keys "$TESTDATA/goldens/models.php.json"
  echo "goldens/models.php.json"
}

guest_script_models() {
  {
    echo "$LAB_CONFIG"
    echo 'cd /tmp; echo "["; first=1'
    while read -r class; do
      echo "[ \$first = 1 ] || echo ','; first=0; php golden-models.php '$class'"
    done
    echo 'echo "]"'
  } | guest
}

# json_encode(), htmlspecialchars() and parse_str() for crates/ferrowall-api; see json.php.
record_json() {
  api=$ROOT/crates/ferrowall-api/testdata/goldens
  to_guest "$ROOT/tools/goldens/json.php" /tmp/golden-json.php
  to_guest "$api/json.cases.json" /tmp/golden-json-cases.json
  to_guest "$api/parse_str.cases.json" /tmp/golden-parse-str-cases.json
  echo 'cd /tmp && php golden-json.php golden-json-cases.json golden-parse-str-cases.json > golden-out.json' | guest
  from_guest /tmp/golden-out.json "$api/json.php.json"
  echo "ferrowall-api goldens/json.php.json"
}

# ConfigMaintenance over the lab config (the installed models, the sections, each
# section's defaults reset) for crates/ferrowall-model; see defaults.php.
record_defaults() {
  to_guest "$ROOT/tools/goldens/defaults.php" /tmp/golden-defaults.php
  lab_to_guest
  guest <<EOF
$LAB_CONFIG
cd /tmp && php golden-defaults.php > golden-out.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/defaults.php.json"
  echo "goldens/defaults.php.json"
}

# Core's FirmwareController over stand-in configd answers for crates/ferrowall-api's
# testdata/firmware; see firmware.php.
record_firmware() {
  dir=$ROOT/crates/ferrowall-api/testdata/firmware
  to_guest "$ROOT/tools/goldens/firmware.php" /tmp/golden-firmware.php
  to_guest "$dir/cases.json" /tmp/golden-firmware-cases.json
  echo 'cd /tmp && php golden-firmware.php golden-firmware-cases.json > golden-out.json' | guest
  from_guest /tmp/golden-out.json "$dir/golden.json"
  echo "ferrowall-api firmware/golden.json"
}

# Password checks and the authenticators for crates/ferrowall-api; see auth.php.
record_auth() {
  api=$ROOT/crates/ferrowall-api/testdata/goldens
  to_guest "$ROOT/tools/goldens/auth.php" /tmp/golden-auth.php
  to_guest "$api/auth.cases.json" /tmp/golden-auth-cases.json
  lab_to_guest
  guest <<EOF
$LAB_CONFIG
cd /tmp && php golden-auth.php golden-auth-cases.json > golden-out.json
EOF
  from_guest /tmp/golden-out.json "$api/auth.php.json"
  echo "ferrowall-api goldens/auth.php.json"
}

# The ACL for crates/ferrowall-api; see acl.php.
record_acl() {
  api=$ROOT/crates/ferrowall-api/testdata/goldens
  to_guest "$ROOT/tools/goldens/acl.php" /tmp/golden-acl.php
  to_guest "$api/acl.cases.json" /tmp/golden-acl-cases.json
  lab_to_guest
  guest <<EOF
$LAB_CONFIG
cd /tmp && php golden-acl.php golden-acl-cases.json > golden-out.json
EOF
  from_guest /tmp/golden-out.json "$api/acl.php.json"
  echo "ferrowall-api goldens/acl.php.json"
}

# The menu API for crates/ferrowall-api; see menu.php.
record_menu() {
  api=$ROOT/crates/ferrowall-api/testdata/goldens
  to_guest "$ROOT/tools/goldens/menu.php" /tmp/golden-menu.php
  to_guest "$api/menu.cases.json" /tmp/golden-menu-cases.json
  lab_to_guest
  guest <<EOF
$LAB_CONFIG
cd /tmp && php golden-menu.php golden-menu-cases.json > golden-out.json
EOF
  from_guest /tmp/golden-out.json "$api/menu.php.json"
  echo "ferrowall-api goldens/menu.php.json"
}

# Every installed form for crates/ferrowall-api; see forms.php.
record_forms() {
  api=$ROOT/crates/ferrowall-api/testdata/goldens
  echo 'rm -rf /tmp/golden-forms && mkdir -p /tmp/golden-forms' | guest
  to_guest "$ROOT/tools/goldens/forms.php" /tmp/golden-forms/forms.php
  echo 'cd /tmp/golden-forms && php forms.php > /tmp/golden-out.json' | guest
  from_guest /tmp/golden-out.json "$api/forms.php.json"
  echo "ferrowall-api goldens/forms.php.json"
  echo 'cd /tmp/golden-forms && rm -rf forms && php forms.php de_DE > /tmp/golden-out.json' | guest
  from_guest /tmp/golden-out.json "$api/forms.de_DE.php.json"
  echo "ferrowall-api goldens/forms.de_DE.php.json"
}

# gettext() in German for every msgid the ported code translates (gettext.php), and the
# German catalog cut down to those msgids for the tests: OPNsense's own .mo, read back with
# Python's gettext module and rebuilt with msgfmt.
record_gettext() {
  to_guest "$ROOT/tools/goldens/gettext.php" /tmp/golden-gettext.php
  echo 'php /tmp/golden-gettext.php de_DE > /tmp/golden-out.json' | guest
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/gettext.php.json"
  work=$(mktemp -d)
  from_guest /usr/local/share/locale/de_DE/LC_MESSAGES/OPNsense.mo "$work/full.mo"
  python3 -I - "$work/full.mo" "$TESTDATA/goldens/gettext.php.json" "$work/subset.po" <<'PY'
import gettext, json, sys
full, recorded, out = sys.argv[1:4]
catalog = gettext.GNUTranslations(open(full, "rb"))._catalog
wanted = set(json.load(open(recorded)))
def quote(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t") + '"'
with open(out, "w", encoding="utf-8") as po:
    po.write('msgid ""\nmsgstr "Content-Type: text/plain; charset=UTF-8\\n"\n\n')
    for msgid in sorted(m for m in catalog if isinstance(m, str) and m in wanted):
        po.write(f"msgid {quote(msgid)}\nmsgstr {quote(catalog[msgid])}\n\n")
PY
  mkdir -p "$TESTDATA/locale/de_DE/LC_MESSAGES"
  msgfmt -o "$TESTDATA/locale/de_DE/LC_MESSAGES/OPNsense.mo" "$work/subset.po"
  rm -rf "$work"
  echo "ferrowall-model goldens/gettext.php.json, locale/de_DE/LC_MESSAGES/OPNsense.mo"
}

# strnatcasecmp() of each pair, as -1, 0 or 1.
record_php() {
  to_guest "$TESTDATA/goldens/strnatcasecmp.cases.json" /tmp/golden-pairs.json
  guest <<'EOF'
php -r '$pairs = json_decode(file_get_contents("/tmp/golden-pairs.json"));
  echo json_encode(array_map(fn($p) => strnatcasecmp($p[0], $p[1]) <=> 0, $pairs)), "\n";' > /tmp/golden-out.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/strnatcasecmp.php.json"
  echo "goldens/strnatcasecmp.php.json"
  # Where the lab's firewall objects are used, and what renaming each does (firewall_refs.php).
  to_guest "$ROOT/tools/goldens/firewall_refs.php" /tmp/golden-firewall-refs.php
  # over lab.in.xml with firewall_lab.xml's sections (the seeded rules and objects)
  combined=$(mktemp)
  sh "$ROOT/tools/goldens/firewall_seed.sh" combine "$combined"
  to_guest "$combined" /tmp/golden-lab.xml
  rm -f "$combined"
  guest <<EOF
$LAB_CONFIG
php /tmp/golden-firewall-refs.php > /tmp/golden-out.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/firewall_refs.json"
  echo "goldens/firewall_refs.json"
  record_rules
}

# What the Filter and DNat models do over the rules lab (firewall_rules.php): the rules'
# priorities, the legacy port forwards' load and save, the Source NAT mode's save, and each
# validation case, one process per case.
record_rules() {
  to_guest "$ROOT/tools/goldens/firewall_rules.php" /tmp/golden-firewall-rules.php
  to_guest "$TESTDATA/xml/legacy_forwards.xml" /tmp/golden-legacy-forwards.xml
  to_guest "$TESTDATA/goldens/firewall_rules.cases.json" /tmp/golden-rules-cases.json
  combined=$(mktemp)
  sh "$ROOT/tools/goldens/firewall_seed.sh" combine-rules "$combined"
  to_guest "$combined" /tmp/golden-lab.xml
  rm -f "$combined"
  count=$(python3 -c "import json, sys; print(len(json.load(open(sys.argv[1]))))" "$TESTDATA/goldens/firewall_rules.cases.json")
  guest <<EOF
$LAB_CONFIG
cd /tmp
php golden-firewall-rules.php facts golden-legacy-forwards.xml > golden-out.json
rm -f golden-lines.json
n=0
while [ \$n -lt $count ]; do php golden-firewall-rules.php validate golden-rules-cases.json \$n >> golden-lines.json; n=\$((n + 1)); done
{ echo '['; sed '\$!s/\$/,/' golden-lines.json; echo ']'; } > golden-validate.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/firewall_rules.json"
  from_guest /tmp/golden-validate.json "$TESTDATA/goldens/firewall_rules.validate.json"
  echo "goldens/firewall_rules.json goldens/firewall_rules.validate.json"
}

# What the OpenVPN model does over the OpenVPN lab (openvpn_rules.php): getInstanceById()
# for the lab's instances and legacy sections, and each validation case, one process per
# case.
record_openvpn() {
  to_guest "$ROOT/tools/goldens/openvpn_rules.php" /tmp/golden-openvpn-rules.php
  to_guest "$TESTDATA/goldens/openvpn_rules.cases.json" /tmp/golden-openvpn-cases.json
  combined=$(mktemp)
  sh "$ROOT/tools/goldens/openvpn_seed.sh" combine "$combined"
  to_guest "$combined" /tmp/golden-lab.xml
  rm -f "$combined"
  count=$(python3 -c "import json, sys; print(len(json.load(open(sys.argv[1]))))" "$TESTDATA/goldens/openvpn_rules.cases.json")
  guest <<EOF
$LAB_CONFIG
cd /tmp
php golden-openvpn-rules.php facts > golden-out.json
rm -f golden-lines.json
n=0
while [ \$n -lt $count ]; do php golden-openvpn-rules.php validate golden-openvpn-cases.json \$n >> golden-lines.json; n=\$((n + 1)); done
{ echo '['; sed '\$!s/\$/,/' golden-lines.json; echo ']'; } > golden-validate.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/openvpn_rules.json"
  from_guest /tmp/golden-validate.json "$TESTDATA/goldens/openvpn_rules.validate.json"
  echo "goldens/openvpn_rules.json goldens/openvpn_rules.validate.json"
}

# What ferrowall's helpers answer for the OpenVPN lab on the guest as it is (openvpn_seed.sh
# lab, port/test/configure.sh first): the Trust helper's parse of each certificate and the
# OpenVPN helper's certificates, keys masked (openvpn_trust.php), for the API tests.
record_openvpn_trust() {
  to_guest "$ROOT/tools/goldens/openvpn_trust.php" /tmp/golden-openvpn-trust.php
  guest <<'EOF'
cd /usr/local/etc/inc && php /tmp/golden-openvpn-trust.php > /tmp/golden-out.json
EOF
  from_guest /tmp/golden-out.json "$ROOT/crates/ferrowall-api/testdata/trust/openvpn.json"
  echo "ferrowall-api trust/openvpn.json"
}

# What the IPsec models do over the IPsec lab (ipsec_rules.php): Swanctl's nodes and
# content and the legacy VTIs configd lists, and each validation case, one process per case.
record_ipsec() {
  to_guest "$ROOT/tools/goldens/ipsec_rules.php" /tmp/golden-ipsec-rules.php
  to_guest "$TESTDATA/goldens/ipsec_rules.cases.json" /tmp/golden-ipsec-cases.json
  combined=$(mktemp)
  sh "$ROOT/tools/goldens/ipsec_seed.sh" combine "$combined"
  to_guest "$combined" /tmp/golden-lab.xml
  rm -f "$combined"
  count=$(python3 -c "import json, sys; print(len(json.load(open(sys.argv[1]))))" "$TESTDATA/goldens/ipsec_rules.cases.json")
  # The key pairs' keys, unmasked, for the cases' placeholders: on the guest only, and gone
  # when the session ends.
  keys=$(mktemp)
  python3 -I - "$HOME/vm/opn-26.7/ipsec_lab.private.xml" "$keys" <<'PY'
import json, re, sys
lab = open(sys.argv[1]).read()
keys = {}
for pair in re.findall(r"<keyPair uuid=[^>]*>(.*?)</keyPair>", lab, re.S):
    name = re.search(r"<name>([^<]*)</name>", pair).group(1)
    for field in ("publicKey", "privateKey"):
        keys["{%s.%s}" % (name, field)] = re.search(rf"<{field}>([^<]*)</{field}>", pair, re.S).group(1).replace("&#10;", "\n")
json.dump(keys, open(sys.argv[2], "w"))
PY
  to_guest "$keys" /tmp/golden-ipsec-keys.json
  rm -f "$keys"
  guest <<EOF
$LAB_CONFIG
trap "cp /tmp/golden-saved.xml /conf/config.xml; rm -f /tmp/golden-ipsec-keys.json" EXIT
cd /tmp
php golden-ipsec-rules.php facts > golden-out.json
php golden-ipsec-rules.php keys golden-ipsec-cases.json > golden-keys.json
rm -f golden-lines.json
n=0
while [ \$n -lt $count ]; do php golden-ipsec-rules.php validate golden-ipsec-cases.json \$n >> golden-lines.json; n=\$((n + 1)); done
{ echo '['; sed '\$!s/\$/,/' golden-lines.json; echo ']'; } > golden-validate.json
rm golden-lines.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/ipsec_rules.json"
  from_guest /tmp/golden-validate.json "$TESTDATA/goldens/ipsec_rules.validate.json"
  from_guest /tmp/golden-keys.json "$TESTDATA/goldens/ipsec_keys.json"
  echo "goldens/ipsec_rules.json goldens/ipsec_rules.validate.json goldens/ipsec_keys.json"
}


# What the WireGuard models do over the WireGuard lab (wireguard_rules.php): Client's,
# Server's and General's nodes and content.
record_wireguard() {
  to_guest "$ROOT/tools/goldens/wireguard_rules.php" /tmp/golden-wireguard-rules.php
  combined=$(mktemp)
  sh "$ROOT/tools/goldens/wireguard_seed.sh" combine "$combined"
  to_guest "$combined" /tmp/golden-lab.xml
  rm -f "$combined"
  guest <<EOF
$LAB_CONFIG
cd /tmp
php golden-wireguard-rules.php facts > golden-out.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/wireguard_rules.json"
  no_keys "$TESTDATA/goldens/wireguard_rules.json"
  echo "goldens/wireguard_rules.json"
}


# What the Unbound model does over the Unbound lab (unbound_rules.php): getNodes(),
# getNodeContent() and `service list`, and each case, one process per case.
record_unbound() {
  to_guest "$ROOT/tools/goldens/unbound_rules.php" /tmp/golden-unbound-rules.php
  to_guest "$TESTDATA/goldens/unbound_rules.cases.json" /tmp/golden-unbound-cases.json
  combined=$(mktemp)
  sh "$ROOT/tools/goldens/unbound_seed.sh" combine "$combined"
  to_guest "$combined" /tmp/golden-lab.xml
  rm -f "$combined"
  count=$(python3 -c "import json, sys; print(len(json.load(open(sys.argv[1]))))" "$TESTDATA/goldens/unbound_rules.cases.json")
  guest <<EOF
$LAB_CONFIG
cd /tmp
php golden-unbound-rules.php facts > golden-out.json
rm -f golden-lines.json
n=0
while [ \$n -lt $count ]; do php golden-unbound-rules.php validate golden-unbound-cases.json \$n >> golden-lines.json; n=\$((n + 1)); done
{ echo '['; sed '\$!s/\$/,/' golden-lines.json; echo ']'; } > golden-validate.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/unbound_rules.json"
  from_guest /tmp/golden-validate.json "$TESTDATA/goldens/unbound_rules.validate.json"
  no_keys "$TESTDATA/goldens/unbound_rules.json"
  no_keys "$TESTDATA/goldens/unbound_rules.validate.json"
  echo "goldens/unbound_rules.json goldens/unbound_rules.validate.json"
}

# What the IDS model does over the IDS lab (ids_rules.php): configd's rule lists, getNodes(),
# getNodeContent(), the policy rules with their rule info, the rule overrides and file
# nodes, and each case, one process per case. The guest must hold the lab's rule files
# installed (`ids_seed.sh start`).
record_ids() {
  to_guest "$ROOT/tools/goldens/ids_rules.php" /tmp/golden-ids-rules.php
  to_guest "$TESTDATA/goldens/ids_rules.cases.json" /tmp/golden-ids-cases.json
  combined=$(mktemp)
  cp "$TESTDATA/xml/lab.in.xml" "$combined"
  python3 -I "$ROOT/tools/goldens/ids_lab.py" into "$combined" "$TESTDATA/xml/ids_lab.xml"
  to_guest "$combined" /tmp/golden-lab.xml
  rm -f "$combined"
  count=$(python3 -c "import json, sys; print(len(json.load(open(sys.argv[1]))))" "$TESTDATA/goldens/ids_rules.cases.json")
  guest <<EOF
$LAB_CONFIG
cd /tmp
php golden-ids-rules.php facts > golden-out.json
rm -f golden-lines.json
n=0
while [ \$n -lt $count ]; do php golden-ids-rules.php validate golden-ids-cases.json \$n >> golden-lines.json; n=\$((n + 1)); done
{ echo '['; sed '\$!s/\$/,/' golden-lines.json; echo ']'; } > golden-validate.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/ids_rules.json"
  from_guest /tmp/golden-validate.json "$TESTDATA/goldens/ids_rules.validate.json"
  no_keys "$TESTDATA/goldens/ids_rules.json"
  no_keys "$TESTDATA/goldens/ids_rules.validate.json"
  echo "goldens/ids_rules.json goldens/ids_rules.validate.json"
}

# What the Monit model does over the Monit lab (monit_rules.php): getNodes(),
# getNodeContent(), and each case with the test types it leaves, one process per case.
record_monit() {
  to_guest "$ROOT/tools/goldens/monit_rules.php" /tmp/golden-monit-rules.php
  to_guest "$TESTDATA/goldens/monit_rules.cases.json" /tmp/golden-monit-cases.json
  combined=$(mktemp)
  cp "$TESTDATA/xml/lab.in.xml" "$combined"
  python3 -I "$ROOT/tools/goldens/monit_lab.py" into "$combined" "$TESTDATA/xml/monit_lab.xml"
  to_guest "$combined" /tmp/golden-lab.xml
  rm -f "$combined"
  count=$(python3 -c "import json, sys; print(len(json.load(open(sys.argv[1]))))" "$TESTDATA/goldens/monit_rules.cases.json")
  guest <<EOF
$LAB_CONFIG
cd /tmp
php golden-monit-rules.php facts > golden-out.json
rm -f golden-lines.json
n=0
while [ \$n -lt $count ]; do php golden-monit-rules.php validate golden-monit-cases.json \$n >> golden-lines.json; n=\$((n + 1)); done
{ echo '['; sed '\$!s/\$/,/' golden-lines.json; echo ']'; } > golden-validate.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/monit_rules.json"
  from_guest /tmp/golden-validate.json "$TESTDATA/goldens/monit_rules.validate.json"
  no_keys "$TESTDATA/goldens/monit_rules.json"
  no_keys "$TESTDATA/goldens/monit_rules.validate.json"
  echo "goldens/monit_rules.json goldens/monit_rules.validate.json"
}

# What the DHCP models do over the DHCP lab (dhcp_rules.php): getNodes(),
# getNodeContent() and `service list`, and each case, one process per case.
record_dhcp() {
  to_guest "$ROOT/tools/goldens/dhcp_rules.php" /tmp/golden-dhcp-rules.php
  to_guest "$TESTDATA/goldens/dhcp_rules.cases.json" /tmp/golden-dhcp-cases.json
  combined=$(mktemp)
  sh "$ROOT/tools/goldens/dhcp_seed.sh" combine "$combined"
  to_guest "$combined" /tmp/golden-lab.xml
  rm -f "$combined"
  count=$(python3 -c "import json, sys; print(len(json.load(open(sys.argv[1]))))" "$TESTDATA/goldens/dhcp_rules.cases.json")
  guest <<EOF
$LAB_CONFIG
# opt1's address, for KeaDhcpv4's autocollect over \`interface list ifconfig\`.
configctl interface reconfigure opt1 >/dev/null
n=0
until ifconfig vtnet1 | grep -q 'inet 192.0.2.1 ' || [ \$n -ge 30 ]; do sleep 1; n=\$((n + 1)); done
cd /tmp
php golden-dhcp-rules.php facts > golden-out.json
rm -f golden-lines.json
n=0
while [ \$n -lt $count ]; do php golden-dhcp-rules.php validate golden-dhcp-cases.json \$n >> golden-lines.json; n=\$((n + 1)); done
{ echo '['; sed '\$!s/\$/,/' golden-lines.json; echo ']'; } > golden-validate.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/dhcp_rules.json"
  from_guest /tmp/golden-validate.json "$TESTDATA/goldens/dhcp_rules.validate.json"
  no_keys "$TESTDATA/goldens/dhcp_rules.json"
  no_keys "$TESTDATA/goldens/dhcp_rules.validate.json"
  echo "goldens/dhcp_rules.json goldens/dhcp_rules.validate.json"
}

# What `Util::cidrRangeIterator()` yields (cidr_range.php), for ferrowall-api's
# wireguard::client cidr_range test.
record_cidr_range() {
  to_guest "$ROOT/tools/goldens/cidr_range.php" /tmp/golden-cidr-range.php
  guest <<'EOF'
cd /tmp && php golden-cidr-range.php > golden-out.json
EOF
  from_guest /tmp/golden-out.json "$ROOT/crates/ferrowall-api/testdata/goldens/cidr_range.json"
  echo "ferrowall-api goldens/cidr_range.json"
}


# The legacy firewall pages' helpers (filter_inc.php) over the rules lab, for
# crates/ferrowall-model/src/filter_inc.rs.
record_filter_inc() {
  to_guest "$ROOT/tools/goldens/filter_inc.php" /tmp/golden-filter-inc.php
  combined=$(mktemp)
  sh "$ROOT/tools/goldens/firewall_seed.sh" combine-rules "$combined"
  to_guest "$combined" /tmp/golden-lab.xml
  rm -f "$combined"
  guest <<EOF
$LAB_CONFIG
cd /tmp
php golden-filter-inc.php > golden-out.json
EOF
  from_guest /tmp/golden-out.json "$TESTDATA/goldens/filter_inc.json"
  echo "goldens/filter_inc.json"
}

case "${1:-}" in
  no_keys) no_keys "$2" ;;
  xml) record_xml ;;
  fields) record_fields ;;
  php) record_php ;;
  rules) record_rules ;;
  openvpn) record_openvpn ;;
  unbound) record_unbound ;;
  dhcp) record_dhcp ;;
  monit) record_monit ;;
  ids) record_ids ;;
  ipsec) record_ipsec ;;
  wireguard) record_wireguard ;;
  cidr_range) record_cidr_range ;;
  openvpn_trust) record_openvpn_trust ;;
  filter_inc) record_filter_inc ;;
  configd) record_configd ;;
  models) record_models ;;
  validate) record_validate ;;
  json) record_json ;;
  defaults) record_defaults ;;
  firmware) record_firmware ;;
  auth) record_auth ;;
  acl) record_acl ;;
  menu) record_menu ;;
  forms) record_forms ;;
  gettext) record_gettext ;;
  *) echo "usage: $0 xml|fields|php|rules|openvpn|unbound|dhcp|monit|ids|ipsec|wireguard|cidr_range|openvpn_trust|filter_inc|configd|models|validate|json|defaults|firmware|auth|acl|menu|forms|gettext" >&2; exit 2 ;;
esac
