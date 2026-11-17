#!/bin/sh
# Records the stock GUI's raw HTTP answers for crates/ferrowall-api/testdata/http/, on the
# throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122). Each case in cases.json is sent
# with curl to the PHP GUI on the guest's port 8441, through an SSH tunnel. A case with
# "session": true is sent signed in, as tools/parity/src/session.js signs in: the login form
# with its CSRF field, then the session cookie and the X-CSRFToken an MVC page carries.
#
#   sh tools/goldens/http.sh
#
# Each answer becomes <name>.json: the status, Content-Type, Location, the names of the
# cookies set, and the body. Session ids and tokens never reach the files.
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
CASES=$ROOT/crates/ferrowall-api/testdata/http/cases.json
OUT=$ROOT/crates/ferrowall-api/testdata/http
PORT=10122
LOCAL=10640
BASE=http://127.0.0.1:$LOCAL
SSH_OPTS="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR"
export SSHPASS="${PARITY_PASS:-opnsense}"
USER_NAME="${PARITY_USER:-root}"
WORK=$(mktemp -d)

sshpass -e ssh $SSH_OPTS -f -N -o ExitOnForwardFailure=yes -L "127.0.0.1:$LOCAL:127.0.0.1:8441" -p $PORT root@127.0.0.1
trap 'pkill -f "127.0.0.1:$LOCAL:127.0.0.1:8441" || true; rm -rf "$WORK"' EXIT

# Signs in: the login page's hidden CSRF field, posted with the login form.
JAR=$WORK/jar
page=$(curl -s -c "$JAR" -b "$JAR" "$BASE/")
field=$(printf '%s' "$page" | sed -n 's/.*<input type="hidden" name="\([^"]*\)" value="\([^"]*\)".*/\1/p' | head -1)
value=$(printf '%s' "$page" | sed -n 's/.*<input type="hidden" name="\([^"]*\)" value="\([^"]*\)".*/\2/p' | head -1)
[ -n "$field" ] || { echo "no CSRF field on the login page" >&2; exit 1; }
curl -s -o /dev/null -c "$JAR" -b "$JAR" \
  --data-urlencode "usernamefld=$USER_NAME" --data-urlencode "passwordfld=$SSHPASS" \
  --data-urlencode "login=1" --data-urlencode "$field=$value" "$BASE/"
TOKEN=$(curl -s -b "$JAR" "$BASE/ui/core/license" | sed -n 's/.*X-CSRFToken", "\([^"]*\)".*/\1/p' | head -1)
[ -n "$TOKEN" ] || { echo "not signed in: no X-CSRFToken on /ui/core/license" >&2; exit 1; }

python3 -I - "$CASES" "$OUT" "$BASE" "$JAR" "$TOKEN" "$WORK" <<'PY'
import json, re, subprocess, sys
cases, out, base, jar, token, work = sys.argv[1:7]
for case in json.load(open(cases)):
    args = ["curl", "-s", "-o", f"{work}/body", "-D", f"{work}/headers", "-w", "%{http_code}",
            "-X", case["method"], base + case["path"]]
    if case["session"]:
        args += ["-b", jar, "-H", f"X-CSRFToken: {token}"]
    if case["method"] in ("POST", "PUT"):
        args += ["-H", "Content-Type: application/json", "--data-binary", case.get("body", "{}")]
    status = subprocess.run(args, capture_output=True, text=True, check=True).stdout
    headers = open(f"{work}/headers", encoding="latin-1").read().splitlines()
    def header(name):
        found = [h.split(":", 1)[1].strip() for h in headers if h.lower().startswith(name.lower() + ":")]
        return found[-1] if found else None
    cookies = sorted({h.split(":", 1)[1].split("=", 1)[0].strip()
                      for h in headers if h.lower().startswith("set-cookie:")})
    body = open(f"{work}/body", "rb").read().decode("utf-8", "replace").replace(token, "<token>")
    record = {"status": int(status), "content_type": header("Content-Type"),
              "location": header("Location"), "cookies": cookies, "body": body}
    with open(f"{out}/{case['name']}.json", "w") as f:
        json.dump(record, f, indent=1, ensure_ascii=False)
        f.write("\n")
    print(f"http/{case['name']}.json {status}")
PY
if grep -lE 'PRIVATE KEY|LS0tLS1CRUdJTiBQUklWQVRFIEtFWS' "$OUT"/*.json; then
  echo "a recording holds a private key" >&2
  exit 1
fi
