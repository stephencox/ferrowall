#!/bin/sh
# check.sh: is there an OPNsense release to carry? The tags of github.com/opnsense/core (or the
# `git ls-remote --tags` listing named by CHECK_TAGS), their newest final release (digits and
# dots only: no beta `27.1.b`, release candidate `26.7.r1` or package revision), against the
# versions ferrowall is verified for (crates/ferrowall-api/guard/*.json, or CHECK_VERIFIED),
# a hotfix `26.7.10p1` counting as its release `26.7.10`. Prints `up to date: …` or
# `new release: …` and exits 0; exits 2 when the tags can't be read.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
UPSTREAM=https://github.com/opnsense/core

if [ -n "${CHECK_TAGS:-}" ]; then
	tags=$(cat "$CHECK_TAGS" 2>/dev/null) || {
		echo "check: can't read $CHECK_TAGS" >&2
		exit 2
	}
else
	tags=$(git ls-remote --tags "$UPSTREAM" 2>/dev/null) || {
		echo "check: can't list the tags of $UPSTREAM" >&2
		exit 2
	}
fi
verified=${CHECK_VERIFIED:-$(for file in "$ROOT"/crates/ferrowall-api/guard/*.json; do
	basename "$file" .json
done)}
# One version a line (CHECK_VERIFIED may separate them with spaces).
verified=$(printf '%s\n' "$verified" | awk '{ for (i = 1; i <= NF; i++) print $i }')

newest=$(printf '%s\n' "$tags" | sed -n 's|.*refs/tags/\([0-9][0-9.]*\)$|\1|p' |
	grep -E '^[0-9]+(\.[0-9]+)*$' | sort -V | tail -1)
if [ -z "$newest" ]; then
	echo "check: no release among the tags" >&2
	exit 2
fi
carried=$(printf '%s\n' "$verified" | sed 's/[^0-9.].*$//' | sort -V | tail -1)
if [ "$(printf '%s\n%s\n' "$carried" "$newest" | sort -V | tail -1)" = "$carried" ]; then
	echo "up to date: OPNsense $newest is verified"
else
	echo "new release: OPNsense $newest (verified: $(printf '%s\n' "$verified" | tr '\n' ' ' | sed 's/ $//; s/ /, /g'))"
fi
