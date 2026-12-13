#!/bin/sh
# notes.sh <version>: one release's notes from CHANGELOG.md, on stdout: the summary and body of
# its "## <version> (<date>)" section, without the heading and without trailing blank lines.
# The section ends at the next release heading ("## " and a digit); a "## " subheading in the
# notes (0.1.0's "## Install") belongs to the section. CHANGELOG overrides the file, for the
# tests. Exit 2: no version given, or none by that name.
set -eu
if [ $# -ne 1 ]; then
	echo "usage: notes.sh <version>" >&2
	exit 2
fi
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
FILE=${CHANGELOG:-$ROOT/CHANGELOG.md}
out=$(awk -v start="## $1 (" '
	index($0, start) == 1 { on = 1; found = 1; next }
	on && /^## [0-9]/ { on = 0 }
	on { print }
	END { if (!found) exit 3 }
' "$FILE") || {
	echo "notes: no $1 in CHANGELOG.md" >&2
	exit 2
}
# The section's blank line after its heading, and the blanks before the next one, are not notes.
printf '%s\n' "$out" | awk 'NF || started { started = 1; lines[++n] = $0 } END { while (n > 0 && lines[n] == "") n--; for (i = 1; i <= n; i++) print lines[i] }'
