#!/bin/sh
# Parity for the legacy pages' saves, on the throwaway VM only: for each case in
# legacy.cases.json (or those whose name starts with $1), the same form saved once through
# the stock page (PHP GUI, guest port 8441) and once through ferrowall (guest port 443, its
# /ferrowall/www/<page> endpoint), each from the same config, and the two config.xml files
# compared with the <revision> block, revision stamps' times, models' persisted_at and
# category uuids (Category::sync() makes them at random) left out. API cases are skipped. Prints each case's result and any backend step
# ferrowall reports as failed; exits non-zero when a config differs. A case's upload goes to
# the stock page as a multipart file and to ferrowall as the file's text in the JSON.
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
PORT=10122
SSH_OPTS="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR"
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)
# The tunnels to both GUIs, stopped by their own PIDs (sshpass and its ssh) when done.
sshpass -e ssh $SSH_OPTS -N -o ExitOnForwardFailure=yes -L "127.0.0.1:10642:127.0.0.1:8441" -L "127.0.0.1:10643:127.0.0.1:443" -p $PORT root@127.0.0.1 &
TUNNEL=$!
trap 'kill $(pgrep -P "$TUNNEL") "$TUNNEL" 2>/dev/null || true; rm -rf "$WORK"' EXIT
n=0
until python3 -c "import socket; socket.create_connection(('127.0.0.1', 10642), 1)" 2>/dev/null; do
  n=$((n + 1))
  [ $n -lt 100 ] || { echo "no tunnel on 10642" >&2; exit 1; }
  sleep 0.2
done
python3 -I - "$ROOT/tools/goldens/legacy.cases.json" "$WORK" "$PORT" "${1:-}" <<'PY'
import json, re, subprocess, sys, time, urllib.parse
cases_file, work, port, only = sys.argv[1:5]
php, rust = "http://127.0.0.1:10642", "http://127.0.0.1:10643"
ssh = ["-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null", "-o", "PreferredAuthentications=password",
       "-o", "PubkeyAuthentication=no", "-o", "LogLevel=ERROR"]
def retried(command, **kwargs):
    """A save restarts sshd; SSH is tried again for a while."""
    for attempt in range(20):
        done = subprocess.run(command, capture_output=True, text=True, **kwargs)
        if done.returncode == 0:
            return done.stdout
        time.sleep(3)
    sys.exit(f"kept failing: {done.stderr}")
def guest(command):
    return retried(["sshpass", "-e", "ssh", *ssh, "-p", port, "root@127.0.0.1", "sh"], input=command)
def put(text):
    open(f"{work}/c.xml", "w").write(text)
    retried(["sshpass", "-e", "scp", *ssh, "-P", port, f"{work}/c.xml", "root@127.0.0.1:/conf/config.xml"])
def settle(case):
    """A save may restart sshd and the web GUI; put both back as the config has them."""
    if not case.get("restarts"):
        return
    guest("configctl openssh restart >/dev/null; configctl webgui restart >/dev/null")
    time.sleep(5)
    for attempt in range(40):
        done = subprocess.run(["curl", "-s", "-o", "/dev/null", "-w", "%{http_code}", php + "/"],
                              capture_output=True, text=True)
        if done.stdout.strip() in ("200", "302"):
            return
        time.sleep(2)
    sys.exit("the stock GUI didn't come back")
def curl(args, jar):
    out = subprocess.run(["curl", "-s", "-o", f"{work}/body", "-w", "%{http_code}", "-c", jar, "-b", jar] + args,
                         capture_output=True, text=True, check=True).stdout
    return int(out), open(f"{work}/body", encoding="utf-8", errors="replace").read()
def sign_in(base, jar):
    _, page = curl([base + "/"], jar)
    field = re.search(r'<input type="hidden" name="([^"]*)" value="([^"]*)"', page)
    curl(["--data-urlencode", "usernamefld=root", "--data-urlencode", "passwordfld=opnsense", "--data-urlencode", "login=1",
          "--data-urlencode", f"{field.group(1)}={field.group(2)}", base + "/"], jar)
def upload_for(case, config):
    """The case's uploaded file (as legacy.sh builds it): the config with the upload's
    replacements, encrypted on the guest by Local::encrypt() when it names a password."""
    upload = case["upload"]
    content = config
    for old, new in upload.get("replace", []):
        content = content.replace(old, new, 1)
    if upload.get("encrypt"):
        open(f"{work}/u.xml", "w").write(content)
        open(f"{work}/u.pass", "w").write(upload["encrypt"])
        open(f"{work}/u.php", "w").write(
            "<?php\nrequire_once 'script/load_phalcon.php';\n"
            "echo (new OPNsense\\Backup\\Local())->encrypt(file_get_contents('/tmp/u.xml'), file_get_contents('/tmp/u.pass'));\n")
        for name in ("u.xml", "u.pass", "u.php"):
            retried(["sshpass", "-e", "scp", *ssh, "-P", port, f"{work}/{name}", f"root@127.0.0.1:/tmp/{name}"])
        content = guest("cd /usr/local/opnsense/mvc && php /tmp/u.php; rm -f /tmp/u.xml /tmp/u.pass /tmp/u.php")
    return content
def no_revision(text):
    """The config without its <revision> block, and each revision stamp's <time> (in a
    <created> or <updated>, make_config_revision_entry()'s) as "{time}": both change on
    every save."""
    text = re.sub(r"<revision>.*?</revision>", "", text, flags=re.S)
    text = re.sub(r"(<(created|updated)>\s*<username>[^<]*</username>\s*<time>)[^<]*(</time>)",
                  r"\1{time}\3", text)
    # A model saved stamps its persisted_at; Category::sync() gives a new category a random
    # uuid on each side.
    text = re.sub(r'persisted_at="[^"]*"', 'persisted_at="{time}"', text)
    return re.sub(r'<category uuid="[^"]*">', '<category uuid="{uuid}">', text)
saved = guest("cat /conf/config.xml")
differ = 0
for case in json.load(open(cases_file)):
    if not case["name"].startswith(only):
        continue
    recording = json.load(open(cases_file.replace("tools/goldens/legacy.cases.json",
                                                  f"crates/ferrowall-api/testdata/legacy/{case['name']}.json")))
    if "api" in case or recording["input_errors"]:
        continue
    base = saved
    for old, new in case.get("replace", []):
        base = base.replace(old, new, 1)
    posted = [tuple(pair) for pair in recording["posted"]]
    try:
        # The stock page.
        put(base)
        jar = f"{work}/php-{case['name']}"
        sign_in(php, jar)
        _, page = curl([f"{php}/{case['page']}"], jar)
        csrf = re.findall(r'<input type="hidden" name="([^"]{17,})" value="([^"]*)"', page)[0]
        upload = upload_for(case, base) if case.get("upload") else None
        fields = [pair for pair in posted if pair[1] != "<upload>"]
        if upload is not None:
            field = case["upload"].get("field", "conffile")
            open(f"{work}/upload.xml", "w").write(upload)
            parts = []
            for name, value in fields + [csrf]:
                parts += ["--form-string", f"{name}={value}"]
            curl(["-X", "POST", *parts, "-F", f"{field}=@{work}/upload.xml;filename=config.xml",
                  f"{php}/{case['page']}"], jar)
        else:
            curl(["-X", "POST", "-H", "Content-Type: application/x-www-form-urlencoded", "--data-binary",
                  urllib.parse.urlencode(posted + [csrf]), f"{php}/{case['page']}"], jar)
        after_php = guest("cat /conf/config.xml")
        put(base)
        settle(case)
        # ferrowall.
        put(base)
        jar = f"{work}/rust-{case['name']}"
        sign_in(rust, jar)
        _, shell = curl([f"{rust}/{case['page']}"], jar)
        token = re.search(r'<meta name="csrf-token" content="([^"]*)"', shell).group(1)
        body = {}
        for name, value in fields:
            if name.endswith("[]"):
                body.setdefault(name[:-2], []).append(value)
            else:
                body[name] = value
        if upload is not None:
            body[field] = upload
            body[f"{field}_name"] = "config.xml"
        status, answer = curl(["-X", "POST", "-H", "Content-Type: application/json", "-H", f"X-CSRFToken: {token}",
                               "--data-binary", json.dumps(body), f"{rust}/ferrowall/www/{case['page']}"], jar)
        after_rust = guest("cat /conf/config.xml")
        same = no_revision(after_php) == no_revision(after_rust)
        failed = json.loads(answer).get("failed_steps") if status == 200 else answer[:200]
        print(f"{case['name']}: {'same' if same else 'DIFFERENT'} config; ferrowall {status}, failed steps {failed}")
        if not same:
            differ += 1
            open(f"{work}/{case['name']}.php.xml", "w").write(no_revision(after_php))
            open(f"{work}/{case['name']}.rust.xml", "w").write(no_revision(after_rust))
            subprocess.run(["diff", f"{work}/{case['name']}.php.xml", f"{work}/{case['name']}.rust.xml"])
    finally:
        put(saved)
        settle(case)
sys.exit(1 if differ else 0)
PY
