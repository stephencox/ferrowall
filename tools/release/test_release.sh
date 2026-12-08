#!/bin/sh
# test_release.sh: the release helpers checked without a VM. state.sh's steps in its dry run;
# compare.sh against stub `node` and `sshpass` first on PATH, which log what they're asked.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
failed=0
fail() {
	echo "not ok: $1"
	failed=1
}
ok() { echo "ok: $1"; }

# "state.sh golden asks the box in order"
RELEASE_DRY_RUN=1 sh "$ROOT/tools/release/state.sh" golden > "$WORK/golden.steps"
last=0
order_ok=1
for step in "scratch.sh reset" "scratch.sh start" http_setup layouts.php \
	"interfaces_seed.sh lab" "lab.sh start" vm-fixture.php trigger_initial_wizard \
	configure.sh deploy-ferrowall.sh; do
	at=$(grep -n -F -- "$step" "$WORK/golden.steps" | head -1 | cut -d: -f1)
	if [ -z "$at" ] || [ "$at" -le "$last" ]; then
		order_ok=0
		echo "  $step at '${at:-missing}' after line $last"
	fi
	last=${at:-$last}
done
[ "$order_ok" = 1 ] && ok "state.sh golden asks the box in order" ||
	fail "state.sh golden asks the box in order"

# "an unknown state is refused"
if sh "$ROOT/tools/release/state.sh" nosuch > "$WORK/nosuch.out" 2>&1; then
	fail "an unknown state is refused (it ran)"
else
	code=$?
	if [ "$code" = 2 ] && grep -q "usage:" "$WORK/nosuch.out"; then
		ok "an unknown state is refused"
	else
		fail "an unknown state is refused (exit $code)"
	fi
fi

# The stubs: node logs its arguments and the user, and fails its NODE_FAIL_AT'th run
# (other than `node -e`, which the scripts use to read JSON and passes through); sshpass logs
# and answers the keys file with a root key.
STUBS=$WORK/bin
mkdir -p "$STUBS"
REAL_NODE=$(command -v node)
cat > "$STUBS/node" <<STUB
#!/bin/sh
if [ "\$1" = "-e" ]; then exec "$REAL_NODE" "\$@"; fi
count=\$(( \$(cat "$WORK/node.count" 2>/dev/null || echo 0) + 1 ))
echo "\$count" > "$WORK/node.count"
echo "user=\${PARITY_USER:-} \$*" >> "$WORK/node.log"
[ "\$count" = "\${NODE_FAIL_AT:-0}" ] && exit 1
exit 0
STUB
cat > "$STUBS/sshpass" <<STUB
#!/bin/sh
echo "\$*" >> "$WORK/sshpass.log"
# Only ssh has a command on its input; scp has none.
case "\$2" in
ssh)
	input=\$(cat)
	case "\$input" in
	*golden-http-keys.json*) echo '{"root":{"key":"k","secret":"s"}}' ;;
	esac
	;;
esac
exit 0
STUB
chmod +x "$STUBS/node" "$STUBS/sshpass"

# "compare.sh golden runs every golden set"
rm -f "$WORK/node.log" "$WORK/node.count"
PATH="$STUBS:$PATH" sh "$ROOT/tools/release/compare.sh" golden --out "$WORK/out" > "$WORK/compare.out" 2>&1 ||
	{ fail "compare.sh golden ran clean"; cat "$WORK/compare.out"; }
log=$WORK/node.log
golden_ok=1
grep -q "bin/parity.mjs" "$log" || { golden_ok=0; echo "  no pages run"; }
for user in root limited deutsch; do
	grep -q "user=$user .*bin/menu.mjs" "$log" || { golden_ok=0; echo "  no menu for $user"; }
done
for set in reads lobby system trust users-backups; do
	grep -q "sets/$set.json .*--verify-config" "$log" || { golden_ok=0; echo "  $set not run with --verify-config"; }
done
for set in firewall vpn services dhcp power; do
	grep -q "sets/$set.json" "$log" && { golden_ok=0; echo "  $set isn't golden's"; }
done
seed=$(grep -n "sets/trust-ca-seed.json .*--side php" "$log" | head -1 | cut -d: -f1)
trust=$(grep -n "sets/trust.json" "$log" | head -1 | cut -d: -f1)
[ -n "$seed" ] && [ -n "$trust" ] && [ "$seed" -lt "$trust" ] || { golden_ok=0; echo "  trust-ca-seed not first on the PHP side"; }
grep -q "compare golden: ok" "$WORK/compare.out" || { golden_ok=0; echo "  no ok line"; }
[ "$golden_ok" = 1 ] && ok "compare.sh golden runs every golden set" ||
	fail "compare.sh golden runs every golden set"

# "a failing set fails the comparison"
rm -f "$WORK/node.log" "$WORK/node.count"
if NODE_FAIL_AT=2 PATH="$STUBS:$PATH" sh "$ROOT/tools/release/compare.sh" golden --out "$WORK/out2" > "$WORK/fail.out" 2>&1; then
	fail "a failing set fails the comparison (exit 0)"
elif grep -q "compare golden: FAILED (" "$WORK/fail.out" && ! grep -q "compare golden: ok" "$WORK/fail.out"; then
	ok "a failing set fails the comparison"
else
	fail "a failing set fails the comparison"
	cat "$WORK/fail.out"
fi

exit "$failed"
