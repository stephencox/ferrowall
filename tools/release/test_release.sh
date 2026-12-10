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
if [ "$order_ok" = 1 ]; then
	ok "state.sh golden asks the box in order"
else
	fail "state.sh golden asks the box in order"
fi

# "the layouts are the state's": WireGuard's widget only where WireGuard is on (vpn); off,
# the port says so where stock still asks service/show (bug row 139), which no page matches.
RELEASE_DRY_RUN=1 sh "$ROOT/tools/release/state.sh" vpn > "$WORK/vpn.steps"
if grep -q "php /tmp/layouts.php golden" "$WORK/golden.steps" &&
	grep -q "php /tmp/layouts.php vpn" "$WORK/vpn.steps" &&
	grep -q "\$state !== 'vpn'" "$ROOT/tools/release/layouts.php"; then
	ok "the layouts are the state's"
else
	fail "the layouts are the state's"
fi

# "a box that never answers stops state.sh, naming the step"
mkdir -p "$WORK/deadbin"
printf '#!/bin/sh\nexit 255\n' > "$WORK/deadbin/sshpass"
printf '#!/bin/sh\nexit 0\n' > "$WORK/scratch.sh"
chmod +x "$WORK/deadbin/sshpass"
if SCRATCH="$WORK/scratch.sh" WAIT_TRIES=2 WAIT_SLEEP=0 PATH="$WORK/deadbin:$PATH" \
	timeout 20 sh "$ROOT/tools/release/state.sh" golden > "$WORK/dead.out" 2>&1; then
	fail "a box that never answers stops state.sh, naming the step (exit 0)"
elif grep -q "state golden: the box didn't answer 'true'" "$WORK/dead.out"; then
	ok "a box that never answers stops state.sh, naming the step"
else
	fail "a box that never answers stops state.sh, naming the step"
	tail -3 "$WORK/dead.out"
fi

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
case "\$*" in
# The CA seed as api.mjs answers it: sent to PHP alone, the config changed on purpose (exit 1);
# SEED_REFUSED: PHP refused it, so the config is as it was.
*trust-ca-seed.json*--side\ php*)
	echo "calls: 3 sent to php"
	if [ -n "\${SEED_REFUSED:-}" ]; then
		echo "config.xml matches verified.xml"
	else
		echo "config.xml DIFFERS FROM verified.xml"
	fi
	exit 1
	;;
# PAGES_DIFF: the pages report's lines for the pages that differ.
*bin/parity.mjs*)
	if [ -n "\${PAGES_DIFF:-}" ]; then
		printf '%b\n' "\$PAGES_DIFF"
		exit 1
	fi
	;;
esac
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
grep -q "sets/trust-ca-seed.json .*--verify-config.*--side php" "$log" || { golden_ok=0; echo "  trust-ca-seed not run with --verify-config"; }
seed=$(grep -n "sets/trust-ca-seed.json .*--side php" "$log" | head -1 | cut -d: -f1)
trust=$(grep -n "sets/trust.json" "$log" | head -1 | cut -d: -f1)
[ -n "$seed" ] && [ -n "$trust" ] && [ "$seed" -lt "$trust" ] || { golden_ok=0; echo "  trust-ca-seed not first on the PHP side"; }
# The firmware check reaches OPNsense's mirror (the box resolves through the VM's network):
# never loaded, while every other page is.
pages_line=$(grep "bin/parity.mjs" "$log" | head -1)
case $pages_line in *"--except /ui/core/firmware#checkupdate"*) ;; *) golden_ok=0 && echo "  the firmware check page isn't excepted" ;; esac
case $pages_line in *--only*) golden_ok=0 && echo "  golden's pages are a partial run (no linked files)" ;; esac
grep -q "compare golden: ok" "$WORK/compare.out" || { golden_ok=0; echo "  no ok line"; }
if [ "$golden_ok" = 1 ]; then
	ok "compare.sh golden runs every golden set"
else
	fail "compare.sh golden runs every golden set"
fi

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

# "known differences pass, a new one fails"
rm -f "$WORK/node.log" "$WORK/node.count"
PAGES_DIFF="229 /ui/index DIFF\n   text not shown: \"go back to previous page\"" PATH="$STUBS:$PATH" \
	sh "$ROOT/tools/release/compare.sh" golden --out "$WORK/out3" > "$WORK/known.out" 2>&1 || true
PAGES_DIFF="229 /ui/index DIFF\n12 /ui/cron DIFF\n   text not shown: \"x\"" PATH="$STUBS:$PATH" \
	sh "$ROOT/tools/release/compare.sh" golden --out "$WORK/out4" > "$WORK/new.out" 2>&1 || true
if grep -q "^pages: ok (known: /ui/index)" "$WORK/known.out" && grep -q "compare golden: ok" "$WORK/known.out" &&
	grep -q "^pages: FAILED (new: /ui/cron;" "$WORK/new.out" && grep -q "compare golden: FAILED (pages)" "$WORK/new.out"; then
	ok "known differences pass, a new one fails"
else
	fail "known differences pass, a new one fails"
	cat "$WORK/known.out" "$WORK/new.out"
fi

# "a seed PHP refused fails"
rm -f "$WORK/node.log" "$WORK/node.count"
if SEED_REFUSED=1 PATH="$STUBS:$PATH" sh "$ROOT/tools/release/compare.sh" golden --out "$WORK/out5" > "$WORK/seed.out" 2>&1; then
	fail "a seed PHP refused fails (exit 0)"
elif grep -q "^api-trust-ca-seed: FAILED" "$WORK/seed.out"; then
	ok "a seed PHP refused fails"
else
	fail "a seed PHP refused fails"
	cat "$WORK/seed.out"
fi

exit "$failed"
