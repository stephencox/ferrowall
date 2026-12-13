#!/bin/sh
# The CI workflow (.github/workflows/ci.yml) run here, job by job. Offline but for the audit
# job: cargo --offline, and the node_modules already installed (no `npm ci`, which would
# download). The audit job fetches the RustSec advisory database and asks npm's registry. Each job's own checks, including
# that some test ran. The freebsd job is a cross-build for x86_64-unknown-freebsd with the
# lab's FreeBSD linker (~/vm/bin/freebsd-cc), and `ferrowall --version` on the throwaway VM
# when it answers on SSH 10122 (CI builds natively on FreeBSD 15.1 instead).
#   sh tools/ci-local.sh            # every job
#   sh tools/ci-local.sh rust ui    # only those
# Jobs: rust, audit, lint, secrets, parity, ui, freebsd. The tools they need besides cargo and
# node: cargo-deny, cargo-audit, cargo-machete, shellcheck, actionlint, zizmor, betterleaks
# (their pinned versions are in .github/workflows/ci.yml).
# Exit status 0 means every job asked for passed; a summary line per job is printed.
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
LOG=$(mktemp -d)
trap 'rm -rf "$LOG"' EXIT
JOBS=${*:-rust audit lint secrets parity ui freebsd}
failed=0

# Each job runs in a subshell of its own, outside any condition: POSIX sh ignores `set -e`
# inside a function called from an `if`, which let a failing fmt, clippy, lint or typecheck
# step pass its job.
job() {
  name=$1
  (
    case "$name" in
      rust) rust ;;
      audit) audit ;;
      lint) lint ;;
      secrets) secrets ;;
      parity) parity ;;
      ui) ui ;;
      freebsd) freebsd ;;
      *) echo "no function for job $name"; exit 1 ;;
    esac
  ) >"$LOG/$name.log" 2>&1
  status=$?
  if [ "$status" -eq 0 ]; then
    echo "$name: ok"
  else
    echo "$name: FAILED (last lines below)"
    tail -n 25 "$LOG/$name.log"
    failed=1
  fi
}

rust() {
  set -e
  cd "$ROOT"
  cargo fmt --all --check
  cargo clippy --offline --workspace --all-targets -- -D warnings
  cargo clippy --offline -p ferrowall-api --test lab -- -D warnings
  cargo test --offline --workspace >"$LOG/rust-test.log" 2>&1 || { tail -n 40 "$LOG/rust-test.log"; return 1; }
  grep -E 'test result: ok\. [1-9][0-9]* passed' "$LOG/rust-test.log" >/dev/null
  if grep -E 'test result: FAILED' "$LOG/rust-test.log"; then return 1; fi
  grep '^test result' "$LOG/rust-test.log" | awk '{s+=$4} END {print "rust tests passed:", s}'
  RUSTDOCFLAGS="-D warnings" cargo doc --offline --workspace --no-deps --quiet
  cargo machete
}

# Known vulnerabilities and licenses in the dependencies: the one job that needs the network.
audit() {
  set -e
  cd "$ROOT"
  cargo deny fetch db
  cargo deny --offline check
  cargo audit
  for dir in . ui tools/parity; do
    (cd "$ROOT/$dir" && npm audit --audit-level=low)
  done
}

parity() {
  set -e
  sh "$ROOT/tools/goldens/test_guards.sh" >"$LOG/guards.log"
  sh "$ROOT/tools/release/test_gui_diff.sh" >"$LOG/gui-diff.log"
  sh "$ROOT/tools/release/test_release.sh" </dev/null >"$LOG/release.log"
  sh "$ROOT/tools/release/test_check.sh" </dev/null >"$LOG/check.log"
  sh "$ROOT/tools/package/test_port.sh" >"$LOG/port.log"
  sh "$ROOT/tools/package/test_distfiles.sh" >"$LOG/distfiles.log"
  sh "$ROOT/tools/package/test_notes.sh" >"$LOG/notes.log"
  node --test "$ROOT/tools/package/test/" >"$LOG/package-node.log"
  sh "$ROOT/tools/goldens/test_recipes.sh" >"$LOG/recipes.log"
  cd "$ROOT/tools/parity"
  npm test >"$LOG/parity-test.log" 2>&1 || { tail -n 40 "$LOG/parity-test.log"; return 1; }
  grep -E '^ℹ pass [1-9][0-9]*$' "$LOG/parity-test.log"
}

# Biome over every JavaScript and TypeScript file, shellcheck over every shell script, and
# the workflows (actionlint, zizmor).
lint() {
  set -e
  cd "$ROOT"
  npx --no-install biome ci
  git ls-files -z '*.sh' | xargs -0 shellcheck
  actionlint -no-color
  zizmor --no-progress --offline .github/workflows
}

# No secret in the tracked files or anywhere in the history (every ref): betterleaks with
# .betterleaks.toml, and test_history.sh. The tree is scanned as git has it, without the
# ignored build output beside it.
secrets() {
  set -e
  cd "$ROOT"
  tree=$(mktemp -d)
  git ls-files -z | tar --null -T - -cf - | tar -xf - -C "$tree"
  (cd "$tree" && betterleaks dir . --no-banner --redact -c "$ROOT/.betterleaks.toml") || {
    rm -rf "$tree"
    return 1
  }
  rm -rf "$tree"
  betterleaks git . --no-banner --redact -c .betterleaks.toml --log-opts=--all
  sh "$ROOT/tools/package/test_history.sh" >"$LOG/history.log"
}

ui() {
  set -e
  cd "$ROOT/ui"
  npm run --silent typecheck
  npm test >"$LOG/ui-test.log" 2>&1 || { tail -n 40 "$LOG/ui-test.log"; return 1; }
  sed 's/\x1b\[[0-9;]*m//g' "$LOG/ui-test.log" | grep -E 'Tests +[1-9][0-9]* passed'
  npm run --silent build
  grep -F '<meta name="csrf-token" content=""' dist/index.html >/dev/null
}

freebsd() {
  set -e
  cd "$ROOT"
  CC_x86_64_unknown_freebsd="$HOME/vm/bin/freebsd-cc" \
    CARGO_TARGET_X86_64_UNKNOWN_FREEBSD_LINKER="$HOME/vm/bin/freebsd-cc" \
    cargo build --offline --release --target x86_64-unknown-freebsd -p ferrowall-api
  binary=target/x86_64-unknown-freebsd/release/ferrowall
  test -x "$binary"
  ssh_box() { sshpass -e ssh -n -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
  scp_box() { sshpass -e scp -q -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5 "$@"; }
  export SSHPASS="${PARITY_PASS:-opnsense}"
  if ssh_box -p 10122 root@127.0.0.1 true 2>/dev/null; then
    scp_box -P 10122 "$binary" root@127.0.0.1:/tmp/ferrowall.ci
    version=$(ssh_box -p 10122 root@127.0.0.1 /tmp/ferrowall.ci --version)
    ssh_box -p 10122 root@127.0.0.1 rm -f /tmp/ferrowall.ci
    echo "on the throwaway: $version"
    test "$version" = "ferrowall $(awk -F'"' '/^version = / { print $2; exit }' "$ROOT/Cargo.toml")"
  else
    echo "built; the throwaway VM isn't up, so --version wasn't run on FreeBSD"
  fi
}

for name in $JOBS; do
  case "$name" in
    rust | audit | lint | secrets | parity | ui | freebsd) job "$name" ;;
    *) echo "unknown job: $name"; failed=1 ;;
  esac
done
for name in $JOBS; do
  [ -f "$LOG/$name.log" ] && grep -E "^(rust tests passed|ℹ pass|on the throwaway|built;)| Tests +[0-9]+ passed" "$LOG/$name.log" | sed "s/^/  $name: /"
done
exit $failed
