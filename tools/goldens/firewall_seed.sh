#!/bin/sh
# On the throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122): makes the Firewall
# objects the part-1 recordings start from, through the stock GUI's own API with root's API
# key from http_setup.php:
#   - an alias of each type but internal and asn. The URL ones point only at TEST-NET-1
#     (192.0.2.1), which never answers, so refreshing them fetches nothing;
#   - a category lab_cat, and an interface group lab_group of lan, applied;
#   - an MVC rule on lab_group from lab_hosts with lab_cat, and the logged block rule
#     lab_block_log (floating, out, to 192.0.2.99), which the filter then applies.
# Then it writes the legacy references into config.xml, as the old pages left them: a filter
# rule (on lab_group, with lab_cat and lab_cat_other, from lab_hosts to lab_ports), a port
# forward to lab_hosts on lab_ports, two outbound NAT rules (from lab_group; from lab_nets to
# lab_group on lab_ports), and a scrub rule on lab_ports. Nothing else on the guest changes.
#   sh tools/goldens/firewall_seed.sh          # seed, as the lab was made
#   sh tools/goldens/firewall_seed.sh record   # the guest's sections into firewall_lab.xml
#   sh tools/goldens/firewall_seed.sh lab      # firewall_lab.xml's sections into the guest
#   sh tools/goldens/firewall_seed.sh combine <file>  # lab.in.xml with them, for recorders
# Part 2's rules and NAT start from `lab` and shaper_seed.sh, then:
#   sh tools/goldens/firewall_seed.sh rules          # the rules, through the stock API
#   sh tools/goldens/firewall_seed.sh record-rules   # the guest's sections into rules_lab.xml
#   sh tools/goldens/firewall_seed.sh rules-lab      # rules_lab.xml's sections into the guest
#   sh tools/goldens/firewall_seed.sh combine-rules <file>  # lab.in.xml with those
# rules makes filter rules on LAN, floating (LAN and lab_group), the group, an inverted LAN
# rule, a disabled one and a shaped TCP one (the shaper_seed.sh pipe, schedule lab_sched,
# overload lab_table); Source NAT in hybrid mode with a rule to lanip; a port forward on lanip
# port 65001 to 192.0.2.10:22; a BINAT of 192.0.2.10 to 198.51.100.10; and an NPTv6 rule in
# 2001:db8::/32. The lab has one interface, LAN, so everything is on it or its group. Every rule matches TEST-NET addresses only. rules_lab.xml holds the same
# sections as firewall_lab.xml plus <interfaces> (where Apply registered lab_group, so rules
# on it are group rules), <schedules> and the TrafficShaper.
# The sections are <nat>, <filter>, <ifgroups> and OPNsense's Firewall Alias, Category and
# Filter, kept in crates/ferrowall-model/testdata/xml/firewall_lab.xml as config.xml has
# them. lab.in.xml stays as it is: the recordings made from it would change. Nor is
# <interfaces> one of them: the group's registration there would change what every
# interface field lists. `scratch.sh reset` undoes all of it.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
LAB=$ROOT/crates/ferrowall-model/testdata/xml/lab.in.xml
FIREWALL_LAB=$ROOT/crates/ferrowall-model/testdata/xml/firewall_lab.xml
RULES_LAB=$ROOT/crates/ferrowall-model/testdata/xml/rules_lab.xml
PORT=10122
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fetch() { scp_box -P $PORT root@127.0.0.1:/conf/config.xml "$WORK/config.xml"; }
store() { scp_box -P $PORT "$WORK/config.xml" root@127.0.0.1:/conf/config.xml; }

# The sections, each as the text config.xml holds it (from its newline and indent on), in
# argv[1]'s file; with argv[2], each copied into that config in its place, or else all of
# them written to firewall_lab.xml.
sections() {
  python3 -I - "$@" <<'PY'
import os, re, sys
source = open(sys.argv[1]).read()
found = []
tags = [("nat", "  "), ("filter", "  "), ("ifgroups", "  "), ("Alias", "      "),
        ("Category", "      "), ("Filter", "      ")]
if os.environ.get("RULES_SECTIONS"):
    tags = [("interfaces", "  ")] + tags + [("schedules", "  "), ("TrafficShaper", "    ")]
for tag, indent in tags:
    pattern = re.compile(rf"\n{indent}<{tag}\b[^>]*?(?:/>|>.*?\n{indent}</{tag}>)", re.S)
    match = pattern.search(source)
    assert match, tag
    found.append((pattern, match.group(0)))
if len(sys.argv) > 2:
    target = open(sys.argv[2]).read()
    for pattern, section in found:
        assert pattern.search(target), section[:40]
        target = pattern.sub(lambda _: section, target, count=1)
    open(sys.argv[2], "w").write(target)
else:
    print("<!-- The firewall sections firewall_seed.sh made through the stock GUI on the throwaway")
    print("     VM (26.7), as its config.xml has them; tests put each into lab.in.xml in its place. -->")
    print("<lab>" + "".join(section for _, section in found) + "\n</lab>")
PY
}

# Part 2's rules; see the top. The schedule goes into config.xml first, as the legacy page
# writes it, so the shaped rule can name it.
rules() {
  fetch
  python3 -I - "$WORK/config.xml" <<'PY'
import sys
path = sys.argv[1]
config = open(path).read()
schedule = """
  <schedules>
    <schedule>
      <name>lab_sched</name>
      <descr>Lab schedule</descr>
      <timerange>
        <position>1,2,3,4,5</position>
        <hour>8:00-17:00</hour>
        <rangedescr>Weekdays</rangedescr>
      </timerange>
    </schedule>
  </schedules>"""
assert config.count("\n  <schedules/>") == 1, "schedules"
open(path, "w").write(config.replace("\n  <schedules/>", schedule))
PY
  store
  scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
  ssh_box -p $PORT root@127.0.0.1 sh <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
post() {
  answer=$(curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1")
  echo "$1: $answer" >&2
  case "$answer" in *'"result":"saved"'*|*'"status":"ok"'*|*'"status":"OK'*) ;; *) exit 1 ;; esac
  echo "$answer" | php -r 'echo json_decode(stream_get_contents(STDIN), true)["uuid"] ?? "";'
}
first() {
  curl -s -u "$auth" "http://127.0.0.1:8441/api/$1" | php -r '$r = json_decode(stream_get_contents(STDIN), true); foreach ($r["rows"] ?? [] as $row) { if (($row[$argv[1]] ?? "") == $argv[2]) { echo $row["uuid"]; break; } }' "$2" "$3"
}
category=$(first firewall/category/search_item name lab_cat)
pipe=$(first trafficshaper/settings/search_pipes description "lab pipe")
table=$(first firewall/alias/search_item name lab_table)
test -n "$category" && test -n "$pipe" && test -n "$table"
# Registered as an interface, as Apply does, so lab_group's rules are group rules.
post firewall/group/reconfigure '{}' >/dev/null
rule() {
  post firewall/filter/add_rule "{\"rule\":{\"enabled\":\"1\",\"ipprotocol\":\"inet\",$1}}" >/dev/null
}
rule "\"action\":\"pass\",\"interface\":\"lan\",\"direction\":\"in\",\"protocol\":\"TCP\",\"source_net\":\"192.0.2.0/24\",\"destination_net\":\"lab_hosts\",\"destination_port\":\"lab_ports\",\"categories\":\"$category\",\"log\":\"1\",\"description\":\"lab_pass\""
rule '"action":"block","quick":"1","interface":"lan,lab_group","direction":"in","protocol":"any","source_net":"any","destination_net":"192.0.2.99","description":"lab_float"'
rule '"action":"pass","interface":"lab_group","direction":"in","protocol":"any","source_net":"192.0.2.0/24","destination_net":"any","description":"lab_on_group"'
rule '"action":"block","interface":"lan","interfacenot":"1","direction":"in","protocol":"any","source_net":"192.0.2.0/24","destination_net":"any","description":"lab_not"'
post firewall/filter/add_rule '{"rule":{"enabled":"0","action":"pass","interface":"lan","direction":"in","ipprotocol":"inet","protocol":"any","source_net":"192.0.2.0/24","destination_net":"any","description":"lab_off"}}' >/dev/null
rule "\"action\":\"pass\",\"interface\":\"lan\",\"direction\":\"in\",\"protocol\":\"TCP\",\"source_net\":\"192.0.2.0/24\",\"destination_net\":\"any\",\"shaper1\":\"$pipe\",\"sched\":\"lab_sched\",\"max-src-conn\":\"10\",\"overload\":\"$table\",\"description\":\"lab_shaped\""
post firewall/filter/apply '{}' >/dev/null
post firewall/source_nat/set '{"filter":{"general":{"snat_mode":"hybrid"}}}' >/dev/null
post firewall/source_nat/add_rule '{"rule":{"enabled":"1","interface":"lan","ipprotocol":"inet","protocol":"any","source_net":"192.0.2.0/24","destination_net":"any","target":"lanip","description":"lab_snat"}}' >/dev/null
post firewall/source_nat/apply '{}' >/dev/null
post firewall/d_nat/add_rule '{"rule":{"interface":"lan","ipprotocol":"inet","protocol":"tcp","source":{"network":"any"},"destination":{"network":"lanip","port":"65001"},"target":"192.0.2.10","local-port":"22","pass":"pass","descr":"lab_rdr"}}' >/dev/null
post firewall/d_nat/apply '{}' >/dev/null
post firewall/one_to_one/add_rule '{"rule":{"enabled":"1","interface":"lan","type":"binat","source_net":"192.0.2.10","destination_net":"any","external":"198.51.100.10","description":"lab_binat"}}' >/dev/null
post firewall/one_to_one/apply '{}' >/dev/null
post firewall/npt/add_rule '{"rule":{"enabled":"1","interface":"lan","source_net":"2001:db8:1::/48","destination_net":"2001:db8:2::/48","description":"lab_npt"}}' >/dev/null
post firewall/npt/apply '{}' >/dev/null
GUEST
  echo "part 2's rules and NAT made and applied"
}

case "${1:-}" in
  record)
    fetch
    sections "$WORK/config.xml" > "$FIREWALL_LAB"
    echo "firewall_lab.xml: the guest's firewall sections"
    exit 0
    ;;
  lab)
    fetch
    sections "$FIREWALL_LAB" "$WORK/config.xml"
    store
    echo "firewall_lab.xml's sections installed"
    exit 0
    ;;
  combine)
    cp "$LAB" "$2"
    sections "$FIREWALL_LAB" "$2"
    exit 0
    ;;
  record-rules)
    fetch
    RULES_SECTIONS=1 sections "$WORK/config.xml" > "$RULES_LAB"
    echo "rules_lab.xml: the guest's firewall, interface, schedule and shaper sections"
    exit 0
    ;;
  rules-lab)
    fetch
    RULES_SECTIONS=1 sections "$RULES_LAB" "$WORK/config.xml"
    store
    echo "rules_lab.xml's sections installed"
    exit 0
    ;;
  combine-rules)
    cp "$LAB" "$2"
    RULES_SECTIONS=1 sections "$RULES_LAB" "$2"
    exit 0
    ;;
  rules)
    rules
    exit 0
    ;;
esac

scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/http-setup.php
ssh_box -p $PORT root@127.0.0.1 sh <<'GUEST'
set -eu
keys=$(php /tmp/http-setup.php limited-pw-1 page-diagnostics-backup-restore)
auth=$(echo "$keys" | php -r '$k = json_decode(stream_get_contents(STDIN), true)["root"]; echo "{$k["key"]}:{$k["secret"]}";')
post() {
  answer=$(curl -s -u "$auth" -H 'Content-Type: application/json' -d "$2" "http://127.0.0.1:8441/api/$1")
  echo "$1: $answer" >&2
  case "$answer" in *'"result":"saved"'*|*'"status":"ok"'*|*'"status":"OK'*) ;; *) exit 1 ;; esac
  echo "$answer" | php -r 'echo json_decode(stream_get_contents(STDIN), true)["uuid"] ?? "";'
}
add_alias() {
  post firewall/alias/add_item "{\"alias\":{\"enabled\":\"1\",\"name\":\"$1\",\"type\":\"$2\",\"content\":\"$3\",\"description\":\"$4\"$5}}" >/dev/null
}
nl='\n'
add_alias lab_hosts host "192.0.2.10${nl}192.0.2.11-192.0.2.12${nl}lab.example" "Lab hosts" ''
add_alias lab_nets network "192.0.2.0/24${nl}2001:db8::/48" "Lab networks" ''
add_alias lab_ports port "80${nl}443${nl}8000:8080" "Lab ports" ''
add_alias lab_nested host "lab_hosts${nl}lab_nets" "" ''
add_alias lab_macs mac "02:00:00${nl}02:00:00:00:00:20" "Lab MACs" ''
add_alias lab_url url "https://192.0.2.1/list.txt" "Lab URL" ''
add_alias lab_table urltable "https://192.0.2.1/table.txt" "Lab URL table" ',"updatefreq":"1"'
add_alias lab_geo geoip "NZ" "Lab GeoIP" ',"proto":"IPv4"'
add_alias lab_group6 dynipv6host "::1000" "Lab dynamic IPv6" ',"interface":"lan"'
add_alias lab_admins authgroup "1999" "Lab admins" ''
add_alias lab_netgroup networkgroup "lab_hosts${nl}lab_nets" "Lab network group" ''
category=$(post firewall/category/add_item '{"category":{"name":"lab_cat","color":"ff8800","auto":"0"}}')
post firewall/group/add_item '{"group":{"ifname":"lab_group","members":"lan","nogroup":"0","sequence":"0","descr":"Lab group"}}' >/dev/null
# Registered as an interface (as Apply does), so a rule can name it.
post firewall/group/reconfigure '{}' >/dev/null
post firewall/filter/add_rule "{\"rule\":{\"enabled\":\"1\",\"action\":\"pass\",\"interface\":\"lab_group\",\"direction\":\"in\",\"ipprotocol\":\"inet\",\"protocol\":\"any\",\"source_net\":\"lab_hosts\",\"destination_net\":\"any\",\"categories\":\"$category\",\"description\":\"Lab rule\"}}" >/dev/null
post firewall/filter/add_rule '{"rule":{"enabled":"1","action":"block","quick":"1","interface":"","direction":"out","ipprotocol":"inet","protocol":"any","source_net":"any","destination_net":"192.0.2.99","log":"1","description":"lab_block_log"}}' >/dev/null
post firewall/filter/apply '{}' >/dev/null
GUEST
fetch
python3 -I - "$WORK/config.xml" <<'PY'
import sys
path = sys.argv[1]
config = open(path).read()
rule = """
    <rule>
      <type>pass</type>
      <interface>lab_group</interface>
      <ipprotocol>inet</ipprotocol>
      <category>lab_cat_other,lab_cat</category>
      <descr>Lab legacy rule</descr>
      <source>
        <address>lab_hosts</address>
      </source>
      <destination>
        <any>1</any>
        <port>lab_ports</port>
      </destination>
    </rule>"""
scrub = """
      <rule>
        <interface>lan</interface>
        <proto>tcp</proto>
        <dstport>lab_ports</dstport>
        <descr>Lab scrub</descr>
      </rule>
    """
forward = """
    <rule>
      <protocol>tcp</protocol>
      <interface>lan</interface>
      <ipprotocol>inet</ipprotocol>
      <target>lab_hosts</target>
      <local-port>80</local-port>
      <descr>Lab port forward</descr>
      <source>
        <any>1</any>
      </source>
      <destination>
        <any>1</any>
        <port>lab_ports</port>
      </destination>
    </rule>"""
assert config.count("\n  <filter>\n    <scrub/>\n  </filter>") == 1, "filter"
config = config.replace("\n  <filter>\n    <scrub/>\n  </filter>",
                        f"\n  <filter>{rule}\n    <scrub>{scrub}</scrub>\n  </filter>")
outbound = """
      <rule>
        <interface>lan</interface>
        <descr>Lab outbound from the group</descr>
        <source>
          <network>lab_group</network>
        </source>
        <destination>
          <any>1</any>
        </destination>
      </rule>
      <rule>
        <interface>lan</interface>
        <target>lab_group</target>
        <dstport>lab_ports</dstport>
        <descr>Lab outbound to the group</descr>
        <source>
          <network>lab_nets</network>
        </source>
        <destination>
          <any>1</any>
        </destination>
      </rule>"""
mode = "\n    <outbound>\n      <mode>automatic</mode>"
assert config.count("\n  <nat>" + mode) == 1, "nat"
config = config.replace("\n  <nat>" + mode, f"\n  <nat>{forward}{mode}{outbound}")
open(path, "w").write(config)
PY
store
echo "firewall seeded; the legacy rules written"
