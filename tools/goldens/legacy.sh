#!/bin/sh
# Records the stock legacy pages' saves for crates/ferrowall-api/testdata/legacy/, on the
# throwaway VM only (~/vm/opn-26.7/scratch.sh, SSH on 10122). For each case in
# legacy.cases.json it does what a browser does: signs in, opens the stock page, takes the
# form's current values from its HTML, changes the case's fields, and posts the form with
# its CSRF field. It then records the page's input errors or, after the redirect, its saved
# message, and what changed in /conf/config.xml: per section, the children whose text or
# attributes changed (never a whole section, which would carry the users' key hashes). The
# config is put back after every case. A case's "upload" posts the form as multipart with a
# file: its "content", or the case's config with the upload's replacements, encrypted on the guest by
# Local::encrypt() when it names a password ("encrypt"). A case with "api" posts its JSON
# "body" to that API path instead and records the answer with the changes; its "before"
# calls (each an "api" path and a "body") are posted first, their effect part of the case's
# starting point; "method": "GET" asks the path with a GET instead. A case with "lab": "interfaces" first puts the sections of
# crates/ferrowall-api/testdata/legacy/interfaces_lab.xml (<interfaces>, <ppps>, <wireless>)
# in the config, as the tests' lab does; with "lab": "rules", rules_lab.xml's sections, as
# firewall_seed.sh rules-lab installs them; with "lab": "ntp", ntp_lab.xml's (ntp_seed.sh);
# with "lab": "opendns", the OpenDNS lab account
# (its password, from ~/vm/opn-26.7/unbound_lab.secrets, is recorded as `masked-password`;
# the Test button is never pressed: it reaches OpenDNS). Every recorded change has its
# password hashes, OTP seeds and password change times masked (`masked-hash`, `masked-seed`,
# `masked-time`), and a page answering JSON (an OTP seed request) has its answer recorded
# with the seed masked. A case with "fetch" asks a stock endpoint as a
# page's script does (its "body" posted as a form) and records the answer. A case's "configd" actions are asked on the guest
# before the post, and their answers recorded with it, for the tests' configd. A page case's
# "before" steps post other page forms first (each a "page" and its "set"); with "only" a
# case or step posts just its "set" fields (a page's own small form, such as Apply). A case's
# "settle" command runs on the guest after its config is put back, and the stock GUI is
# waited for. The
# case's "files" are removed before it and after it, and recorded (mode, then content) as
# the post left them.
#
#   sh tools/goldens/legacy.sh                  # every case
#   sh tools/goldens/legacy.sh general_         # only the cases whose name starts so
#
# LEGACY_CASES and LEGACY_OUT name another cases file and output directory, and LEGACY_KEEP=1
# keeps each case's changes for the next one instead of putting the config back: how
# interfaces_seed.sh makes items through the stock pages.
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
CASES=${LEGACY_CASES:-$ROOT/tools/goldens/legacy.cases.json}
OUT=${LEGACY_OUT:-$ROOT/crates/ferrowall-api/testdata/legacy}
LAB=$ROOT/crates/ferrowall-api/testdata/legacy/interfaces_lab.xml
RULES_LAB=$ROOT/crates/ferrowall-model/testdata/xml/rules_lab.xml
PORT=10122
LOCAL=10641
SSH_OPTS="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR"
export SSHPASS="${PARITY_PASS:-opnsense}"
WORK=$(mktemp -d)

# The tunnel to the stock GUI, stopped by its own PIDs (sshpass and its ssh) when done.
sshpass -e ssh $SSH_OPTS -N -o ExitOnForwardFailure=yes -L "127.0.0.1:$LOCAL:127.0.0.1:8441" -p $PORT root@127.0.0.1 &
TUNNEL=$!
trap 'kill $(pgrep -P "$TUNNEL") "$TUNNEL" 2>/dev/null || true; rm -rf "$WORK"' EXIT
n=0
until python3 -c "import socket, sys; socket.create_connection(('127.0.0.1', int(sys.argv[1])), 1)" "$LOCAL" 2>/dev/null; do
  n=$((n + 1))
  [ $n -lt 100 ] || { echo "no tunnel on $LOCAL" >&2; exit 1; }
  sleep 0.2
done

python3 -I - "$CASES" "$OUT" "http://127.0.0.1:$LOCAL" "$WORK" "$PORT" "${1:-}" "${LEGACY_KEEP:-}" "$LAB" "$RULES_LAB" "$ROOT" <<'PY'
import html, html.parser, json, os, re, subprocess, sys, time, urllib.parse
import xml.etree.ElementTree as ET

cases_file, out, base, work, port, only, keep, lab_file, rules_lab_file, root = sys.argv[1:11]
sys.path.insert(0, os.path.join(root, "tools/goldens"))
sys.dont_write_bytecode = True  # no __pycache__ beside the recorders
import ntp_lab
ntp_lab_file = os.path.join(root, "crates/ferrowall-model/testdata/xml/ntp_lab.xml")
ssh_opts = ["-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null",
            "-o", "PreferredAuthentications=password", "-o", "PubkeyAuthentication=no",
            "-o", "LogLevel=ERROR"]
# `limited` (and `readonly`, `deutsch`) are http_setup.php's, added first when a chosen case
# signs in as one of them, with the tests' lab's password and privilege; a case's "replace"
# gives `limited` the privileges it needs.
PASSWORDS = {"root": "opnsense", "limited": "limited-pw-1", "readonly": "limited-pw-1", "deutsch": "limited-pw-1"}

def totp_now(seed="GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"):
    """`{totp}` in a case: the RFC 6238 token for the lab seed now (the tests compute their own)."""
    import base64, hashlib, hmac, struct
    digest = hmac.new(base64.b32decode(seed), struct.pack(">Q", int(time.time()) // 30), hashlib.sha1).digest()
    offset = digest[19] & 15
    return "%06d" % ((struct.unpack(">I", digest[offset:offset + 4])[0] & 0x7fffffff) % 1000000)

def retried(command, **kwargs):
    """A save restarts sshd; SSH is tried again for a while."""
    for attempt in range(20):
        done = subprocess.run(command, capture_output=True, text=True, **kwargs)
        if done.returncode == 0:
            return done.stdout
        time.sleep(3)
    sys.exit(f"{command[3:6]} kept failing: {done.stderr}")

def guest(command):
    return retried(["sshpass", "-e", "ssh", *ssh_opts, "-p", port, "root@127.0.0.1", "sh"], input=command)

def to_guest(local, remote):
    retried(["sshpass", "-e", "scp", *ssh_opts, "-P", port, local, f"root@127.0.0.1:{remote}"])

def upload_for(case, config):
    """A case's uploaded file: the case's config with the upload's replacements, encrypted by
    OPNsense's own Local::encrypt() on the guest when the upload names a password."""
    upload = case["upload"]
    # "content": the file's own text (a leap-second table), not the config.
    content = upload["content"] if "content" in upload else config
    for old, new in upload.get("replace", []):
        if old not in content:
            sys.exit(f"{case['name']}: upload: {old!r} is not in the config")
        content = content.replace(old, new, 1)
    path = f"{work}/upload.xml"
    open(path, "w").write(content)
    if upload.get("encrypt"):
        to_guest(path, "/tmp/legacy-upload.xml")
        open(f"{work}/pass", "w").write(upload["encrypt"])
        to_guest(f"{work}/pass", "/tmp/legacy-upload.pass")
        open(f"{work}/encrypt.php", "w").write(
            "<?php\nrequire_once 'script/load_phalcon.php';\n"
            "echo (new OPNsense\\Backup\\Local())->encrypt(file_get_contents('/tmp/legacy-upload.xml'), "
            "file_get_contents('/tmp/legacy-upload.pass'));\n")
        to_guest(f"{work}/encrypt.php", "/tmp/legacy-encrypt.php")
        encrypted = guest("cd /usr/local/opnsense/mvc && php /tmp/legacy-encrypt.php; "
                          "rm -f /tmp/legacy-upload.xml /tmp/legacy-upload.pass /tmp/legacy-encrypt.php")
        if "---- BEGIN config.xml ----" not in encrypted:
            sys.exit(f"{case['name']}: the upload didn't encrypt")
        open(path, "w").write(encrypted)
    return path

def wait_for_gui():
    """A save may restart the web GUI (detached, after 3 s); the next case waits for it."""
    time.sleep(5)
    for attempt in range(40):
        done = subprocess.run(["curl", "-s", "-o", "/dev/null", "-w", "%{http_code}", base + "/"],
                              capture_output=True, text=True)
        if done.stdout.strip() in ("200", "302"):
            return
        time.sleep(2)
    sys.exit("the stock GUI didn't come back")

def curl(args, jar):
    command = ["curl", "-s", "-o", f"{work}/body", "-D", f"{work}/headers", "-w", "%{http_code}",
               "-c", jar, "-b", jar]
    status = subprocess.run(command + args, capture_output=True, text=True, check=True).stdout
    headers = open(f"{work}/headers", encoding="utf-8", errors="replace").read()
    location = re.search(r"(?im)^location:\s*(\S+)", headers)
    body = open(f"{work}/body", encoding="utf-8", errors="replace").read()
    return int(status), (location.group(1) if location else None), body

class Form(html.parser.HTMLParser):
    """The fields of the page's main form as a browser would submit them unchanged."""
    def __init__(self):
        super().__init__()
        self.fields, self.select, self.textarea, self.csrf, self.in_form = [], None, None, None, False
        self.option = None
    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form" and a.get("method", "").lower() == "post":
            self.in_form = True
        if not self.in_form:
            return
        name = a.get("name")
        if "disabled" in a and tag in ("input", "select", "textarea"):
            # A browser submits no disabled control (NTP's pool checkbox, sent as a hidden copy).
            name = None
        if tag == "input" and name:
            kind = a.get("type", "text").lower()
            if kind == "hidden" and self.csrf is None and len(name) > 16:
                self.csrf = (name, a.get("value", ""))
            elif self.csrf is not None and name == self.csrf[0]:
                pass
            elif kind in ("checkbox", "radio"):
                if "checked" in a:
                    self.fields.append((name, a.get("value", "on")))
            elif kind not in ("submit", "button", "file", "image", "reset"):
                self.fields.append((name, a.get("value", "")))
        elif tag == "select" and name:
            self.select = (name, "multiple" in a, [], [])
        elif tag == "option" and self.select:
            # An option without a value attribute submits its text.
            self.option = [a.get("value"), "", "selected" in a]
        elif tag == "textarea" and name:
            self.textarea = [name, ""]
    def handle_data(self, data):
        if self.textarea is not None:
            self.textarea[1] += data
        if self.option is not None:
            self.option[1] += data
    def handle_endtag(self, tag):
        if tag == "option" and self.option is not None and self.select:
            value, text, selected = self.option
            value = value if value is not None else " ".join(text.split())
            self.select[3].append(value)
            if selected:
                self.select[2].append(value)
            self.option = None
        if tag == "select" and self.select:
            name, multiple, chosen, options = self.select
            if not chosen and not multiple and options:
                chosen = [options[0]]
            self.fields += [(name, value) for value in chosen]
            self.select = None
        elif tag == "textarea" and self.textarea is not None:
            self.fields.append(tuple(self.textarea))
            self.textarea = None
        elif tag == "form":
            self.in_form = False

def sign_in(user):
    jar = f"{work}/jar-{user}"
    # A fresh session each case: a still valid one would be sent on past the sign-in form.
    if os.path.exists(jar):
        os.remove(jar)
    _, _, page = curl([base + "/"], jar)
    field = re.search(r'<input type="hidden" name="([^"]*)" value="([^"]*)"', page)
    if field is None:
        sys.exit(f"no sign-in form at {base}/: {page[:400]!r}")
    curl(["--data-urlencode", f"usernamefld={user}", "--data-urlencode", f"passwordfld={PASSWORDS[user]}",
          "--data-urlencode", "login=1", "--data-urlencode", f"{field.group(1)}={field.group(2)}",
          base + "/"], jar)
    return jar

def errors(page):
    found = re.search(r'alert alert-danger.*?<ul>(.*?)</ul>', page, re.S)
    return [html.unescape(item) for item in re.findall(r"<li>(.*?)</li>", found.group(1), re.S)] if found else []

def info(page):
    found = re.search(r'alert alert-info"[^>]*>.*?<div style="margin-top: 8px;">(.*?)</div>', page, re.S)
    return html.unescape(re.sub(r"<[^>]+>", "", found.group(1))).strip() if found else None

def node(element, parent=None):
    """An element as compared: a revision stamp's <time> (make_config_revision_entry(), in
    <created> or <updated>) is "{time}", as it changes on every save."""
    text = (element.text or "").strip()
    if element.tag == "time" and parent in ("created", "updated"):
        text = "{time}"
    return {"attrs": dict(sorted(element.attrib.items())), "text": text,
            "children": [[child.tag, node(child, element.tag)] for child in element]}

def changes(before, after):
    """Per section, the children (by tag, every occurrence) whose content changed."""
    result = {}
    old = {section.tag: section for section in ET.fromstring(before)}
    new = {section.tag: section for section in ET.fromstring(after)}
    for tag in sorted(set(old) | set(new)):
        if tag == "revision":
            continue
        a, b = old.get(tag), new.get(tag)
        if a is None or b is None or (len(a) == 0 and len(b) == 0):
            if (None if a is None else node(a)) != (None if b is None else node(b)):
                result[tag] = {"": [node(b)] if b is not None else []}
            continue
        names = sorted({child.tag for child in a} | {child.tag for child in b})
        changed = {}
        for name in names:
            was = [node(child) for child in a if child.tag == name]
            now = [node(child) for child in b if child.tag == name]
            if was != now:
                changed[name] = now
        if changed:
            result[tag] = changed
    return result

HASH = re.compile(r"\$(2y|6|argon2id)\$")

def masked(value, tag=None):
    """The changes with every password hash as `masked-hash`, a non-empty OTP seed as
    `masked-seed` and a password's change time as `masked-time` (each differs per run, and
    none belongs in the repo)."""
    if isinstance(value, dict) and "children" in value and "text" in value:
        text = value["text"]
        if text and HASH.search(text):
            value["text"] = "masked-hash"
        elif text and tag == "otp_seed":
            value["text"] = "masked-seed"
        elif text and tag == "pwd_changed_at":
            value["text"] = "masked-time"
        for child_tag, child in value["children"]:
            masked(child, child_tag)
    elif isinstance(value, dict):
        for key, item in value.items():
            masked(item, key)
    elif isinstance(value, list):
        for item in value:
            masked(item, tag)
    return value

# The OpenDNS lab's account (unbound_seed.sh's): its password is the lab secret in
# ~/vm/opn-26.7/unbound_lab.secrets, written to the guest only and masked in every recording.
OPENDNS_SECRETS = os.path.expanduser("~/vm/opn-26.7/unbound_lab.secrets")

def opendns_password():
    return open(OPENDNS_SECRETS).read().split()[0]

def with_lab(config, kind):
    """The config with the lab's sections in place of its own (or added): interfaces_lab.xml's
    for "interfaces", rules_lab.xml's for "rules" (as firewall_seed.sh rules-lab installs them),
    the OpenDNS lab account's <opendns> for "opendns"."""
    if kind == "opendns":
        section = ("\n  <opendns>\n    <username>lab-opendns</username>\n    <password>"
                   + opendns_password() + "</password>\n    <host>lab-net</host>\n  </opendns>")
        pattern = re.compile(r"\n  <opendns\b[^>]*?(?:/>|>.*?\n  </opendns>)", re.S)
        if pattern.search(config):
            return pattern.sub(lambda _: section, config, count=1)
        return config.replace("\n</opnsense>", f"{section}\n</opnsense>", 1)
    if kind == "ntp":
        # ntp_seed.sh's sections, as `ntp_seed.sh lab` puts them in.
        return ntp_lab.into_config(config, open(ntp_lab_file).read())
    if kind == "rules":
        lab = open(rules_lab_file).read()
        tags = [("interfaces", "  "), ("nat", "  "), ("filter", "  "), ("ifgroups", "  "),
                ("Alias", "      "), ("Category", "      "), ("Filter", "      "),
                ("schedules", "  "), ("TrafficShaper", "    ")]
    else:
        lab = open(lab_file).read()
        tags = [("interfaces", "  "), ("ppps", "  "), ("wireless", "  ")]
    for tag, indent in tags:
        # The sections at the fixture's indent, as config.xml indents them.
        pattern = re.compile(rf"\n{indent}<{tag}\b[^>]*?(?:/>|>.*?\n{indent}</{tag}>)", re.S)
        section = pattern.search(lab).group(0)
        if pattern.search(config):
            config = pattern.sub(lambda _: section, config, count=1)
        else:
            config = config.replace("\n</opnsense>", f"{section}\n</opnsense>", 1)
    return config

chosen = [case for case in json.load(open(cases_file)) if case["name"].startswith(only)]
if any(case.get("user", "root") != "root" for case in chosen):
    # http_setup.php's users, as http.sh adds them; the save restarts sshd.
    to_guest(os.path.join(root, "tools/goldens/http_setup.php"), "/tmp/legacy-http-setup.php")
    guest("php /tmp/legacy-http-setup.php limited-pw-1 page-diagnostics-backup-restore > /dev/null || true")
saved = guest("cat /conf/config.xml")
for case in json.load(open(cases_file)):
    if not case["name"].startswith(only):
        continue
    config = with_lab(saved, case["lab"]) if case.get("lab") in ("interfaces", "rules", "opendns", "ntp") else saved
    for old, new in case.get("replace", []):
        if old not in config:
            sys.exit(f"{case['name']}: {old!r} is not in the config")
        config = config.replace(old, new, 1)
    open(f"{work}/config.xml", "w").write(config)
    to_guest(f"{work}/config.xml", "/conf/config.xml")
    try:
        answers = {event: guest(f"configctl {event}") for event in case.get("configd", [])}
        jar = sign_in(case.get("user", "root"))
        if "fetch" in case:
            # A stock endpoint as the page's script fetches it: a GET, or a form POST with the
            # CSRF header jQuery sends; its status, redirect, content type and body recorded.
            _, _, ui = curl([f"{base}/{case.get('ui', 'interfaces_ppps_edit.php')}"], jar)
            token = re.search(r'X-CSRFToken", "([^"]*)"', ui).group(1)
            args = [f"{base}/{case['fetch']}"]
            if "body" in case:
                args = ["-X", "POST", "-H", f"X-CSRFToken: {token}", "--data-binary",
                        urllib.parse.urlencode(case["body"]), *args]
            status, location, answer = curl(args, jar)
            headers = open(f"{work}/headers", encoding="utf-8", errors="replace").read()
            kind = re.search(r"(?im)^content-type:\s*(.+?)\s*$", headers)
            record = {"fetch": case["fetch"], "body": case.get("body"), "status": status,
                      "location": location, "content_type": kind.group(1) if kind else None, "answer": answer,
                      "lab": case.get("lab"), "replace": case.get("replace", []), "configd": answers}
            open(f"{out}/{case['name']}.json", "w").write(json.dumps(record, indent=1, ensure_ascii=False) + "\n")
            print(f"legacy/{case['name']}.json {status} fetch")
            continue
        if "api" in case:
            # An API call: JSON with the CSRF token a UI page carries; its answer and what it
            # changed are recorded.
            _, _, ui = curl([f"{base}{case.get('ui', '/ui/core/license')}"], jar)
            token = re.search(r'X-CSRFToken", "([^"]*)"', ui).group(1)
            for call in case.get("before", []):
                curl(["-X", "POST", "-H", "Content-Type: application/json", "-H", f"X-CSRFToken: {token}",
                      "--data-binary", json.dumps(call.get("body", {})), f"{base}{call['api']}"], jar)
            if case.get("method") == "GET":
                # A GET as the page's script asks it (a getter's answer differs from its POST).
                status, _, answer = curl([f"{base}{case['api']}"], jar)
            else:
                status, _, answer = curl(["-X", "POST", "-H", "Content-Type: application/json", "-H", f"X-CSRFToken: {token}",
                                          "--data-binary", json.dumps(case.get("body", {})), f"{base}{case['api']}"], jar)
            time.sleep(case.get("settle", 0))
            after = guest("cat /conf/config.xml")
            record = {"api": case["api"], "method": case.get("method", "POST"), "user": case.get("user", "root"), "lab": case.get("lab"), "replace": case.get("replace", []),
                      "before": case.get("before", []), "body": case.get("body", {}), "status": status, "answer": json.loads(answer),
                      "changes": changes(config, after)}
            text = json.dumps(record, indent=1, ensure_ascii=False) + "\n"
            if re.search(r"PRIVATE KEY|\$6\$|\$2y\$", text):
                sys.exit(f"{case['name']} held a key or a hash; not written")
            open(f"{out}/{case['name']}.json", "w").write(text)
            print(f"legacy/{case['name']}.json {status} api")
            continue
        def page_form(step):
            """The step's page as a browser posts it: the form's current values with the
            step's changes, or (with "only") just its fields, as a page's own small form."""
            url = f"{base}/{step['page']}"
            _, _, page = curl([url], jar)
            form = Form()
            form.feed(page)
            kept = [] if step.get("only") else form.fields
            fields = [(n, v) for n, v in kept if n not in step.get("set", {}) and n not in step.get("unset", [])]
            for name, value in step.get("set", {}).items():
                for item in (value if isinstance(value, list) else [value]):
                    fields.append((name, item.replace("{totp}", totp_now())))
            submit = [] if step.get("only") else [(step.get("submit", "Submit"), "Save")]
            return url, form, list(fields) + submit
        for path in case.get("files", []):
            guest(f"rm -f {path}")
        before_posted = []
        for step in case.get("before", []):
            url, form, fields = page_form(step)
            curl(["-X", "POST", "-H", "Content-Type: application/x-www-form-urlencoded",
                  "--data-binary", urllib.parse.urlencode(fields + [form.csrf]), url], jar)
            before_posted.append(fields)
        page_url, form, posted = page_form(case)
        if "upload" in case:
            # A file upload: the form as multipart, the file under its field; the recording
            # keeps only "<upload>" (the file is the config, hashes and all).
            field = case["upload"].get("field", "conffile")
            path = upload_for(case, config)
            parts = []
            for name, value in posted + [form.csrf]:
                parts += ["--form-string", f"{name}={value}"]
            status, location, answer = curl(["-X", "POST", *parts, "-F", f"{field}=@{path};filename=config.xml",
                                             page_url], jar)
            posted = posted + [(field, "<upload>")]
        else:
            body = urllib.parse.urlencode(posted + [form.csrf])
            status, location, answer = curl(["-X", "POST", "-H", "Content-Type: application/x-www-form-urlencoded",
                                             "--data-binary", body, page_url], jar)
        message = None
        if location:
            _, _, after_page = curl([urllib.parse.urljoin(page_url, location)], jar)
            message = info(after_page)
        else:
            message = info(answer)
        # A page that restarts the web GUI sends the browser on to its new address.
        restart = re.search(r"window\.location\.assign\('([^']*)'\)", answer)
        after = guest("cat /conf/config.xml")
        record = {"page": case["page"], "user": case.get("user", "root"), "lab": case.get("lab"), "replace": case.get("replace", []),
                  "upload": case.get("upload"),
                  "posted": posted, "status": status, "location": location, "savemsg": message,
                  "input_errors": errors(answer), "changes": masked(changes(config, after)),
                  "restart_url": html.unescape(restart.group(1)) if restart else None,
                  "configd": answers, "before": case.get("before", []), "before_posted": before_posted,
                  "files": {path: guest(f"[ -e {path} ] && {{ stat -f %Lp {path}; cat {path}; }} || true")
                            for path in case.get("files", [])}}
        try:
            # A page that answers JSON itself (the Password page's OTP seed request).
            reply = json.loads(answer)
        except ValueError:
            reply = None
        if isinstance(reply, dict):
            seed = reply.get("otp_seed")
            record["answer"] = json.loads(json.dumps(reply).replace(seed, "masked-seed")) if seed else reply
        text = json.dumps(record, indent=1, ensure_ascii=False) + "\n"
        if case.get("lab") == "opendns":
            # The lab account's password as `masked-password` (a password the case itself
            # posts is in the cases file already).
            text = text.replace(json.dumps(opendns_password())[1:-1], "masked-password")
            if opendns_password() in text:
                sys.exit(f"{case['name']} held the OpenDNS lab password; not written")
        found = re.search(r"PRIVATE KEY|\$6\$\$|\$2y\$|\$argon2id\$", text)
        if found:
            sys.exit(f"{case['name']} held a key or a hash at {text[max(0, found.start() - 120):found.start()]!r}; not written")
        open(f"{out}/{case['name']}.json", "w").write(text)
        print(f"legacy/{case['name']}.json {status} {len(record['input_errors'])} errors")
    finally:
        for path in case.get("files", []):
            guest(f"rm -f {path}")
        if keep:
            saved = guest("cat /conf/config.xml")
        else:
            open(f"{work}/config.xml", "w").write(saved)
            to_guest(f"{work}/config.xml", "/conf/config.xml")
        if case.get("restarts"):
            # Put the services the save changed back as the saved config has them.
            guest("configctl openssh restart >/dev/null; configctl webgui restart >/dev/null")
            wait_for_gui()
        if case.get("settle"):
            # What the save reloaded (OpenDNS's `dns reload`), run again on the config put
            # back, and the stock GUI waited for.
            guest(f"{case['settle']} >/dev/null")
            wait_for_gui()
PY
