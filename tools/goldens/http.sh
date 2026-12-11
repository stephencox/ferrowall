#!/bin/sh
# Records the stock GUI's raw HTTP answers for crates/ferrowall-api/testdata/http/, on the
# throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122). Each case in cases.json is sent
# with curl to the PHP GUI on the guest's port 8441, through an SSH tunnel. A case's "client"
# is anonymous, root, limited, readonly, deutsch (German as their own language) or
# fresh_root (signed in as tools/parity/src/session.js signs in: the login form with its CSRF
# field, then the cookie and the page's X-CSRFToken), or apikey, apikey_bad or
# apikey_limited; "form" posts a login form in a fresh session. First http_setup.php adds
# the users `limited`, `readonly` and `deutsch` and API keys, on that VM only.
#
#   sh tools/goldens/http.sh            # every case
#   sh tools/goldens/http.sh hasync_     # only the cases whose name starts so
#   HTTP_EXCLUDE="hasync_status_" sh tools/goldens/http.sh hasync_   # but not these
#
# Each answer becomes <name>.json: the status, Content-Type, Location, the names of the
# cookies set, and the body. Session ids and tokens never reach the files. A case with
# "configd" records what configd answers that action with at that point instead (the
# replay's fake configd answers so from there on); a path or body naming {uuidN} gets the Nth
# uuid an earlier case of the run made; "wait" sleeps that many seconds first, for
# configd's cached answers to expire; "guest" runs a command on the guest there instead.
# A "configd" case with "php" asks it through PHP's Backend, as the GUI does; with "exact" too,
# the replay answers with it whole (configctl adds or drops line ends PHP sees).
# A case with "zip" records a zip answer as its members' names.
# A "configd" case with "keep_uuids" keeps the uuids in its answer (the lab's own instances,
# which the replay's fake configd must name); with "run", that command is what runs on the
# guest instead (the event's own quotes are undone as configd undoes them).
set -eu
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
CASES=$ROOT/crates/ferrowall-api/testdata/http/cases.json
OUT=$ROOT/crates/ferrowall-api/testdata/http
PORT=10122
LOCAL=10640
BASE=http://127.0.0.1:$LOCAL
SSH_OPTS="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR"
ssh_box() { sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
scp_box() { sshpass -e scp -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR "$@"; }
export SSHPASS="${PARITY_PASS:-opnsense}"
USER_NAME="${PARITY_USER:-root}"
WORK=$(mktemp -d)

TUNNEL=
trap '[ -z "$TUNNEL" ] || kill "$TUNNEL" 2>/dev/null || true; rm -rf "$WORK"' EXIT

LIMITED_PASS=limited-pw-1
LIMITED_PRIV=page-diagnostics-backup-restore
scp_box -P $PORT "$ROOT/tools/goldens/http_setup.php" root@127.0.0.1:/tmp/golden-http-setup.php >/dev/null
# Saving the config restarts sshd, which can drop this session; the keys go to a file and
# are fetched once SSH answers again.
echo "php /tmp/golden-http-setup.php $LIMITED_PASS $LIMITED_PRIV > /tmp/golden-http-keys.json" | ssh_box -p $PORT root@127.0.0.1 sh || true
for _ in 1 2 3 4 5 6 7 8 9 10; do
  scp_box -P $PORT root@127.0.0.1:/tmp/golden-http-keys.json "$WORK/keys.json" >/dev/null 2>&1 && break
  sleep 3
done
python3 -c "import json, sys; json.load(open(sys.argv[1]))" "$WORK/keys.json"
# The tunnel goes up once the setup's save (and sshd's restart) is over; its PID is kept to
# end it alone. The save's sshd restart can come a moment later and drop the tunnel, so it
# counts as up only when it still answers five seconds on; else it is opened again.
for try in 1 2 3 4 5 6 7 8 9 10; do
  if ssh_box -f -N -o ExitOnForwardFailure=yes -L "127.0.0.1:$LOCAL:127.0.0.1:8441" -p $PORT root@127.0.0.1; then
    TUNNEL=$(pgrep -n -f -- "-L 127.0.0.1:$LOCAL:127.0.0.1:8441 -p $PORT" || true)
    sleep 5
    if [ -n "$TUNNEL" ] && kill -0 "$TUNNEL" 2>/dev/null &&
      python3 -c "import socket, sys; socket.create_connection(('127.0.0.1', int(sys.argv[1])), 2)" "$LOCAL" 2>/dev/null; then
      break
    fi
    [ -z "$TUNNEL" ] || kill "$TUNNEL" 2>/dev/null || true
    TUNNEL=
  fi
  [ "$try" -lt 10 ] || { echo "no tunnel on $LOCAL" >&2; exit 1; }
  sleep 3
done

python3 -I - "$CASES" "$OUT" "$BASE" "$WORK" "$USER_NAME" "$SSHPASS" "$LIMITED_PASS" "${1:-}" "$PORT" "$SSH_OPTS" "$ROOT/tools/goldens/wireguard_lab.public" <<'PY2'
import base64, json, os, re, shlex, subprocess, sys, time
# A private key's PEM, base64-encoded (an export's payload): the encoding of its header,
# as far as it depends on the header alone.
PEM_KEY_B64 = "(?:%s)" % "|".join(
    re.escape(base64.b64encode(header.encode()).decode()[: len(header) // 3 * 4])
    for header in (f"-----BEGIN {kind}PRIVATE KEY" for kind in ("", "RSA ", "EC ", "ENCRYPTED "))
)
cases, out, base, work, root_user, root_pass, limited_pass, only, port, ssh_opts, wireguard_public = sys.argv[1:12]
# The WireGuard lab's public keys and the all-zero test key: the only WireGuard-form keys a
# recording keeps.
WIREGUARD_KEYS = set(open(wireguard_public).read().split())
# The DHCP lab's TSIG secret (dhcp_seed.sh), recorded as base64 of `masked-tsig` so the field
# still validates in the replays (crates/ferrowall-model/testdata/xml/dhcp_lab.xml).
DHCP_SECRETS = os.path.expanduser("~/vm/opn-26.7/dhcp_lab.secrets")

# The Services part-3 labs' passwords (monit_seed.sh's), recorded as `masked-password`, the
# value the labs' recorded sections hold.
SERVICES3_SECRETS = os.path.expanduser("~/vm/opn-26.7/services3_lab.secrets")

def services3_secret(body):
    if not os.path.exists(SERVICES3_SECRETS):
        return body
    for secret in open(SERVICES3_SECRETS).read().split():
        body = body.replace(secret, "masked-password")
    return body

def dhcp_secret(body):
    """The DHCP lab's TSIG secret as `bWFza2VkLXRzaWc=`, plain or JSON-escaped."""
    if not os.path.exists(DHCP_SECRETS):
        return body
    for secret in open(DHCP_SECRETS).read().split():
        body = body.replace(secret, "bWFza2VkLXRzaWc=").replace(secret.replace("/", "\\/"), "bWFza2VkLXRzaWc=")
    return body

def wireguard_keys(body):
    """WireGuard's keys: an instance's private key, a peer's PSK and a generated pair share
    the public keys' form, so every key but the lab's public ones and the all-zero test key
    is masked (tests/http/lab.rs wireguard_secrets()). A key holding a `/` is written
    escaped (`\\/`) in a JSON answer, and a key starting a line of multi-line text follows an
    escaped `\\n`, `\\t` or `\\r`."""
    return re.sub(r'(?:(?<![A-Za-z0-9+/\\])|(?<=\\[ntr]))(?:[A-Za-z0-9+]|\\?/){42}[AEIMQUYcgkosw048]=',
                  lambda key: key.group(0) if key.group(0).replace("\\/", "/") in WIREGUARD_KEYS else "masked-key", body)
keys = json.load(open(f"{work}/keys.json"))

def curl(args, jar=None):
    command = ["curl", "-s", "-o", f"{work}/body", "-D", f"{work}/headers", "-w", "%{http_code}"]
    if jar:
        command += ["-c", jar, "-b", jar]
    return subprocess.run(command + args, capture_output=True, text=True, check=True).stdout

def login_form(jar, path="/"):
    """The login page's hidden CSRF field, for a fresh session in `jar`."""
    curl([base + path], jar)
    page = open(f"{work}/body", encoding="utf-8", errors="replace").read()
    field = re.search(r'<input type="hidden" name="([^"]*)" value="([^"]*)"', page)
    if not field:
        sys.exit("no CSRF field on the login page")
    return field.group(1), field.group(2)

def sign_in(name, user, password, page="/ui/core/license"):
    """A signed-in session, and its CSRF token from a page the user may open."""
    jar = f"{work}/jar-{name}"
    field, value = login_form(jar)
    curl(["--data-urlencode", f"usernamefld={user}", "--data-urlencode", f"passwordfld={password}",
          "--data-urlencode", "login=1", "--data-urlencode", f"{field}={value}", base + "/"], jar)
    curl([base + page], jar)
    token = re.search(r'X-CSRFToken", "([^"]*)"', open(f"{work}/body").read())
    if not token:
        sys.exit(f"not signed in as {user}")
    return jar, token.group(1)

class Sessions(dict):
    """Each client signed in when a case first needs it: a page in German leaves its locale
    in the PHP process that served it, and OPNsense 26.7.10 answers later API key calls
    there in German (upstream-php-bugs #73), so no one signs in before they're needed."""
    SIGN_IN = {
        "root": lambda: sign_in("root", root_user, root_pass),
        "limited": lambda: sign_in("limited", "limited", limited_pass, "/diag_backup.php"),
        "readonly": lambda: sign_in("readonly", "readonly", limited_pass),
        "deutsch": lambda: sign_in("deutsch", "deutsch", limited_pass, "/diag_backup.php"),
    }

    def __contains__(self, client):
        return client in self.SIGN_IN

    def __missing__(self, client):
        self[client] = self.SIGN_IN[client]()
        return self[client]

sessions = Sessions()
UUID = re.compile(r"[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}")
made = []  # the uuids add actions returned, for {uuid0}, {uuid1}… in later paths
secrets = [root_pass, limited_pass] + [k["key"] for k in keys.values()] + [k["secret"] for k in keys.values()]

def openvpn_keys(text):
    """Every OpenVPN key (a static key, a tls-crypt-v2 or auth-token key), as configd prints
    it or JSON-escaped, its lines between BEGIN and END as `masked-key`."""
    def masked(match):
        newline = "\\n" if "\\n" in match[2] else "\n"
        return f"-----BEGIN OpenVPN {match[1]}-----{newline}masked-key{newline}-----END OpenVPN {match[1]}-----"
    return re.sub(r"-----BEGIN OpenVPN (.+?)-----(.*?)-----END OpenVPN \1-----", masked, text, flags=re.S)

PEM_KEY = re.compile(r"-----BEGIN (?:RSA |EC |ENCRYPTED )?PRIVATE KEY-----.*?-----END (?:RSA |EC |ENCRYPTED )?PRIVATE KEY-----\n?", re.S)

def export_download(body):
    """Client Export's download: a text file's content with its keys masked (base64 again),
    an archive's as its members' names and sizes. The answer is written back as PHP's
    json_encode() writes it."""
    try:
        answer = json.loads(body)
    except ValueError:
        return body
    if not isinstance(answer, dict) or not isinstance(answer.get("content"), str):
        return body
    data = base64.b64decode(answer["content"])
    if str(answer.get("filetype", "")).startswith("text/"):
        text = openvpn_keys(PEM_KEY.sub("<private key>\n", data.decode("utf-8", "replace")))
        answer["content"] = base64.b64encode(text.encode()).decode()
    else:
        import io, tarfile, zipfile
        if data[:2] == b"PK":
            members = [(i.filename, i.file_size) for i in zipfile.ZipFile(io.BytesIO(data)).infolist()]
        else:
            members = [(m.name, m.size) for m in tarfile.open(fileobj=io.BytesIO(data)).getmembers()]
        # No < or >: the stock GUI escapes them for a session's answer, which would hide this.
        answer["content"] = "archive: " + ", ".join(f"{name} {size}" for name, size in members)
    return json.dumps(answer, separators=(",", ":")).replace("/", "\\/")

# HTTP_EXCLUDE: prefixes recorded by runs of their own (rerecord.sh's longer prefixes).
exclude = os.environ.get("HTTP_EXCLUDE", "").split()
for case in json.load(open(cases)):
    if not case["name"].startswith(only) or any(case["name"].startswith(x) for x in exclude):
        continue
    if "wait" in case:
        # configd's cached answers (cache_ttl) left to expire first, so the case sees the
        # config as it now is.
        time.sleep(case["wait"])
    if "guest" in case:
        # A step on the guest at this point of the sequence (state the cases need, such as
        # files a page reads), with nothing recorded; the replay's test sets the same up.
        ran = subprocess.run(["sshpass", "-e", "ssh", "-n", *ssh_opts.split(), "-p", port, "root@127.0.0.1",
                              case["guest"]], check=True, capture_output=True, text=True)
        if case.get("record"):
            # What the step printed (a file the stock GUI left, say), kept for the test.
            with open(f"{out}/{case['name']}.json", "w") as f:
                json.dump({"guest": case["guest"], "body": UUID.sub("<uuid>", ran.stdout)}, f, indent=1, ensure_ascii=False)
                f.write("\n")
        print(f"guest: {case['guest']}")
        continue
    if "configd" in case:
        # What configd answers to `configd` at this point of the sequence (for the replay's
        # fake configd from here on), as configctl prints it on the guest.
        # A job an earlier case made is named by its uuid ({uuid0}…), as in a path.
        # `run`, when given, is what runs on the guest for it: configctl takes the quotes the
        # service base puts around a name ('ipsec' status) literally.
        action = case.get("run", case["configd"])
        for index, uuid in enumerate(made):
            action = action.replace("{uuid%d}" % index, uuid)
        if case.get("php"):
            # `php`: asked as the GUI asks it, through PHP's Backend::configdRun() (26.7.10's
            # configctl answers some actions differently from what the GUI's own call gets).
            remote = ("php -r 'require_once \"/usr/local/opnsense/mvc/script/load_phalcon.php\"; "
                      "echo (new OPNsense\\Core\\Backend())->configdRun($argv[1]);' -- " + shlex.quote(action))
        else:
            # the words as configd reads PHP's event (its quotes undone, '' an empty word),
            # each quoted again for the guest's shell: configctl would pass the quotes on
            # literally, and since 26.7.10 `pluginctl -D "''"` answers [] where '' meant all
            remote = "configctl -- " + " ".join(shlex.quote(word) for word in shlex.split(action))
        answer = subprocess.run(["sshpass", "-e", "ssh", "-n", *ssh_opts.split(), "-p", port, "root@127.0.0.1",
                                 remote],
                                capture_output=True, text=True, check=True).stdout
        with open(f"{out}/{case['name']}.json", "w") as f:
            # `keep_uuids`: the answer names the lab's own instances (uuids the repository
            # already holds), which the replay's fake configd must answer with.
            body = openvpn_keys(answer) if case.get("keep_uuids") else UUID.sub("<uuid>", openvpn_keys(answer))
            if case["name"].startswith("wireguard_"):
                body = wireguard_keys(body)
            body = services3_secret(dhcp_secret(body))
            json.dump({"configd": case["configd"], "body": body}, f, indent=1, ensure_ascii=False)
            f.write("\n")
        with open(f"{work}/written", "a") as written:
            written.write(f"{out}/{case['name']}.json\n")
        print(f"http/{case['name']}.json configd")
        continue
    client = case.get("client", "root" if case.get("session") else "anonymous")
    args, jar = ["-X", case["method"]], None
    if client == "fresh_root":
        jar, token = sign_in(case["name"], root_user, root_pass)
        args += ["-H", f"X-CSRFToken: {token}"]
    elif client in sessions:
        jar, token = sessions[client]
        if case.get("csrf", True):
            args += ["-H", f"X-CSRFToken: {token}"]
    elif client.startswith("apikey"):
        owner, secret = ("limited" if "limited" in client else "root"), None
        key = keys[owner]
        secret = "wrong" if client.endswith("bad") else key["secret"]
        token = base64.b64encode(f"{key['key']}:{secret}".encode()).decode()
        args += ["-H", f"Authorization: Basic {token}"]
    if "form" in case:
        jar = f"{work}/jar-form-{case['name']}"
        fields = dict(case["form"])
        if case.get("csrf", True):
            field, value = login_form(jar)
            fields[field] = value
        else:
            curl([base + "/"], jar)
        if fields.get("passwordfld") == "<root>":
            fields["passwordfld"] = root_pass
        for name, value in fields.items():
            args += ["--data-urlencode", f"{name}={value}"]
    elif "body" in case or case["method"] in ("POST", "PUT", "PATCH"):
        body = case.get("body", "{}")
        for index, uuid in enumerate(made):
            body = body.replace("{uuid%d}" % index, uuid)
        args += ["-H", f"Content-Type: {case.get('content_type', 'application/json')}", "--data-binary", body]
    path = case["path"]
    for index, uuid in enumerate(made):
        path = path.replace("{uuid%d}" % index, uuid)
    status = curl(args + [base + path], jar)
    headers = open(f"{work}/headers", encoding="latin-1").read().splitlines()
    def header(name):
        found = [h.split(":", 1)[1].strip() for h in headers if h.lower().startswith(name.lower() + ":")]
        return found[-1] if found else None
    cookies = sorted({h.split(":", 1)[1].split("=", 1)[0].strip() for h in headers if h.lower().startswith("set-cookie:")})
    raw = open(f"{work}/body", "rb").read()
    body = raw.decode("utf-8", "replace")
    if case.get("zip"):
        # A zip download: its members' names (sorted), or "not a zip".
        import io, zipfile
        try:
            body = json.dumps(sorted(zipfile.ZipFile(io.BytesIO(raw)).namelist()))
        except zipfile.BadZipFile:
            body = "not a zip"
    # As they are, and JSON-escaped (a `/` written `\/`).
    body = services3_secret(body)
    for secret in secrets:
        body = body.replace(secret, "<secret>").replace(secret.replace("/", "\\/"), "<secret>")
    for _, token in sessions.values():
        body = body.replace(token, "<token>")
    try:
        answer = json.loads(body)
        if isinstance(answer, dict) and UUID.fullmatch(str(answer.get("uuid", ""))):
            made.append(answer["uuid"])
    except ValueError:
        pass
    if "/api/captiveportal/voucher/generate_vouchers" in case.get("path", ""):
        # Generated voucher passwords never reach the files.
        body = re.sub(r'"password":"(?:\\.|[^"\\])*"', '"password":"masked-voucher-password"', body)
    if "/api/openvpn/export/download" in case.get("path", ""):

        body = export_download(body)
    body = UUID.sub("<uuid>", body)
    body = openvpn_keys(body)
    # Password and API secret hashes (crypt()'s $2y$, $6$, $5$, $1$, and Argon2's) never reach
    # the files.
    body = re.sub(r'\$(?:2[aby]|6|5|1|argon2i|argon2id)\$(?:\\.|[^"\\;\s<])+', "<hash>", body)
    # Private keys never reach the files: a PEM key (JSON-escaped), and base64 of one as
    # config.xml keeps it (Trust's `prv`), each as one placeholder.
    body = re.sub(r'-----BEGIN (?:RSA |EC |ENCRYPTED )?PRIVATE KEY-----.*?-----END (?:RSA |EC |ENCRYPTED )?PRIVATE KEY-----(?:\\n)?',
                  "<private key>", body, flags=re.S)
    # IPsec's secrets: a PSK's value, a key pair's private key (whatever is left of it), a
    # generated pair, swanctl.conf's `secret = ` lines (tests/http/lab.rs ipsec_secrets()).
    if case["name"].startswith("ipsec_"):
        body = re.sub(r'"Key":"(?:\\.|[^"\\])+"', '"Key":"<psk>"', body)
        body = re.sub(r'"privateKey":"(?:\\.|[^"\\])+"', '"privateKey":"<private key>"', body)
        body = re.sub(r'"pubkey":"(?:\\.|[^"\\])+"', '"pubkey":"<public key>"', body)
        body = re.sub(r'"privkey":"(?:\\.|[^"\\])+"', '"privkey":"<private key>"', body)
        body = re.sub(r'secret = [^\\\s]+', 'secret = <psk>', body)
        # OpenSSL's error in a key's message is whatever the PHP worker had queued (#62).
        body = re.sub(r'((?:load potentially invalid|fetch details for|generate sanitized) (?:public|private) key(?: in PEM format)?: )[^"]*', r'\1<openssl error>', body)
    if case["name"].startswith("wireguard_"):
        body = wireguard_keys(body)
    body = dhcp_secret(body)
    # A PKCS#12 export holds its key (under a passphrase the case names): never kept.
    body = re.sub(r'"payload_b64":"[^"]*"', '"payload_b64":"<pkcs12>"', body)
    body = re.sub(PEM_KEY_B64 + r'[A-Za-z0-9+/=]*', "<private key>", body)
    record = {"status": int(status), "content_type": header("Content-Type"),
              "location": header("Location"), "cookies": cookies, "body": body}
    with open(f"{out}/{case['name']}.json", "w") as f:
        json.dump(record, f, indent=1, ensure_ascii=False)
        f.write("\n")
    with open(f"{work}/written", "a") as written:
        written.write(f"{out}/{case['name']}.json\n")
    print(f"http/{case['name']}.json {status}")
PY2
# Nor any of the IPsec or WireGuard labs' secrets (their seeds' files, one per line), as
# they are or JSON-escaped, nor a WireGuard-form key wireguard_lab.public doesn't list:
# record.sh's no_keys over every answer this run wrote deletes one and stops.
for secrets in "$HOME/vm/opn-26.7/ipsec_lab.secrets" "$HOME/vm/opn-26.7/wireguard_lab.secrets" "$HOME/vm/opn-26.7/services3_lab.secrets"; do
  if [ -s "$secrets" ] && { grep -lFf "$secrets" "$OUT"/*.json || sed 's|/|\\/|g' "$secrets" | grep -lFf /dev/stdin "$OUT"/*.json; }; then
    echo "a recording holds a lab secret ($secrets)" >&2
    exit 1
  fi
done
if [ -s "$WORK/written" ]; then
  while read -r written; do
    sh "$ROOT/tools/goldens/record.sh" no_keys "$written"
  done <"$WORK/written"
fi
if grep -lE 'PRIVATE KEY-----|BEGIN ENCRYPTED|LS0tLS1CRUdJTiBQUklWQVRFIEtFWS|LS0tLS1CRUdJTiBSU0EgUFJJVkFURSBLRVkt|LS0tLS1CRUdJTiBFQyBQUklWQVRFIEtFWS|[0-9a-f]{32}(\\r)?\\n[0-9a-f]{32}' "$OUT"/*.json; then
  echo "a recording holds a private key" >&2
  exit 1
fi
