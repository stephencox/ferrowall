"""Writes the validation cases that validate.php records, from the constraint definitions
the core models use (copied, with their options), each in a one-off model:

    python3 tools/goldens/validate_cases.py > crates/ferrowall-model/testdata/goldens/validate.cases.json
    sh tools/goldens/record.sh validate
"""
import json, sys
U1 = "11111111-1111-4111-8111-111111111111"
U2 = "22222222-2222-4222-8222-222222222222"
U3 = "33333333-3333-4333-8333-333333333333"

def c(name, typ, body="", msg=None):
    m = f"<ValidationMessage>{msg}</ValidationMessage>" if msg is not None else ""
    return f"<{name}>{m}<type>{typ}</type>{body}</{name}>"

def cons(*parts):
    return "<Constraints>" + "".join(parts) + "</Constraints>"

def add(*fields):
    return "<addFields>" + "".join(f"<field{i+1}>{f}</field{i+1}>" for i, f in enumerate(fields)) + "</addFields>"

def items(tag, inner, rows):
    """An array section `tag`s.`tag` and its stored rows: [(uuid, {field: value})]."""
    xml = f"<{tag}s><{tag} type=\"ArrayField\">{inner}</{tag}></{tag}s>"
    config = f"<{tag}s>" + "".join(
        f"<{tag} uuid=\"{u}\">" + "".join(f"<{k}>{v}</{k}>" for k, v in row.items()) + f"</{tag}>"
        for u, row in rows) + f"</{tag}s>"
    return xml, config

def flat(values):
    return "".join(f"<{k}>{v}</{k}>" for k, v in values.items())

cases = []
def case(name, items_xml, config=None, sets=(), validate=None, document=None):
    entry = {"name": name, "items": items_xml}
    if config is not None:
        entry["config"] = config
    if document is not None:
        entry["document"] = document
    entry["sets"] = list(sets)
    if validate is not None:
        entry["validate"] = validate
    cases.append(entry)

# ---- UniqueConstraint (Firewall\Category, Kea reservations, IPsec)
category = ('<name type="TextField"><Required>Y</Required><Mask>/[^,]+/</Mask>'
            + cons(c("check001", "UniqueConstraint", msg="A category with this name already exists."))
            + '</name><auto type="BooleanField"/>')
x, cfg = items("category", category, [(U1, {"name": "a", "auto": "0"}), (U2, {"name": "b", "auto": "0"})])
case("UniqueConstraint a duplicate in an array", x, cfg,
     [{"categorys": {"category": {U2: {"name": "a"}}}}], [f"categorys.category.{U2}", "category"])

def kea(ci):
    opt = f"<caseInsensitive>{ci}</caseInsensitive>" if ci else ""
    return ('<subnet type="TextField"/><hw_address type="TextField">'
            + cons(c("check001", "UniqueConstraint", opt + add("subnet"), "Duplicate entry exists."))
            + '</hw_address>')
rows = [(U1, {"subnet": "s1", "hw_address": "AA:BB"}), (U2, {"subnet": "s1", "hw_address": "cc:dd"}),
        (U3, {"subnet": "s2", "hw_address": "aa:bb"})]
for label, ci in [("case insensitive", "Y"), ("case sensitive with N", "N"), ("case sensitive by default", None)]:
    x, cfg = items("reservation", kea(ci), rows)
    case(f"UniqueConstraint addFields {label}", x, cfg,
         [{"reservations": {"reservation": {U2: {"hw_address": "aa:bb"}}}}])

plain = '<name type="TextField">' + cons(c("check001", "UniqueConstraint", msg="Taken.")) + '</name>'
x, cfg = items("entry", plain, [(U1, {"name": ""}), (U2, {"name": "0"}), (U3, {"name": "x"})])
case("UniqueConstraint empty values are skipped", x, cfg, [{"entrys": {"entry": {U3: {"name": "0"}}}}])
x, cfg = items("entry", plain.replace('<name type="TextField">', '<name type="TextField"><Required>Y</Required>'),
               [(U1, {"name": ""}), (U2, {"name": ""}), (U3, {"name": "x"})])
case("UniqueConstraint required empty values", x, cfg, [{"entrys": {"entry": {U3: {"name": ""}}}}],
     [None, "golden."])
case("UniqueConstraint outside an array", plain + '<other type="TextField"/>', "<name>a</name><other>a</other>",
     [{"name": "b"}, {"name": "a"}, {"other": "b"}])
x, cfg = items("entry", '<opts>' + plain + '</opts>', [])
cfg = (f'<entrys><entry uuid="{U1}"><opts><name>a</name></opts></entry>'
       f'<entry uuid="{U2}"><opts><name>a</name></opts></entry></entrys>')
case("UniqueConstraint deeper than an item", x, cfg)
x, cfg = items("entry", '<name type="TextField">' + cons(c("check001", "UniqueConstraint")) + '</name>',
               [(U1, {"name": "a"}), (U2, {"name": "b"})])
case("UniqueConstraint without a message", x, cfg, [{"entrys": {"entry": {U2: {"name": "a"}}}}])

secret = ('<name type="TextField">' + cons(c("check001", "UniqueConstraint", add("secret"), "Taken.")) + '</name>'
          '<secret type="UpdateOnlyTextField"/>')
x, cfg = items("entry", secret, [(U1, {"name": "a", "secret": "s1"}), (U2, {"name": "a", "secret": "s2"})])
case("UniqueConstraint reads fields as strings", x, cfg)

# ---- ComparedToFieldConstraint (Routing\Gateways)
gw = ('<latencylow type="IntegerField"><MinimumValue>1</MinimumValue><Constraints>'
      '<ValidationMessage>The low latency threshold needs to be lower than the high latency threshold.</ValidationMessage>'
      '<type>ComparedToFieldConstraint</type><field>latencyhigh</field><operator>lt</operator></Constraints></latencylow>'
      '<latencyhigh type="IntegerField"><MinimumValue>1</MinimumValue><Constraints>'
      '<ValidationMessage>The high latency threshold needs to be higher than the low latency threshold.</ValidationMessage>'
      '<type>ComparedToFieldConstraint</type><field>latencylow</field><operator>gt</operator></Constraints></latencyhigh>')
case("ComparedToFieldConstraint in the unnamed form of Gateways is ignored", gw,
     "<latencylow>200</latencylow><latencyhigh>500</latencyhigh>", [{"latencylow": "500", "latencyhigh": "100"}])
ops = ["lt", "lte", "gt", "gte", "eq", "neq", "bogus"]
compared = ('<x type="TextField">' + cons(*[
    c(f"check{i+1:03}", "ComparedToFieldConstraint", f"<field>y</field><operator>{op}</operator>", f"x {op} y fails.")
    for i, op in enumerate(ops)]) + '</x><y type="TextField"/>')
for x_value, y_value in [("5", "5"), ("4", "5"), ("6", "5"), (" 5", "5abc"), ("abc", "1e1"), ("abc", "def"),
                         ("\n5", ".5"), ("0x1A", "1"), ("1.5", "1.50"), ("5", ""), ("", "5"), ("1e3", " 999 ")]:
    case(f"ComparedToFieldConstraint x={json.dumps(x_value)} y={json.dumps(y_value)}", compared,
         "<x>0</x><y>0</y>", [{"x": x_value, "y": y_value}])
case("ComparedToFieldConstraint with a missing field or operator",
     '<x type="TextField">' + cons(
         c("check001", "ComparedToFieldConstraint", "<field>nope</field><operator>lt</operator>", "nope"),
         c("check002", "ComparedToFieldConstraint", "<field>y</field>", "no operator"),
         c("check003", "ComparedToFieldConstraint", "<operator>lt</operator>", "no field"),
         c("check004", "ComparedToFieldConstraint", "<field>y</field><operator>0</operator>", "operator 0")) +
     '</x><y type="TextField"/>', "<x>0</x><y>0</y>", [{"x": "9", "y": "1"}])

# ---- DependConstraint (Wireguard\Server)
wg = ('<disableroutes type="BooleanField"><Required>Y</Required>'
      + cons(c("check001", "DependConstraint", add("gateway"), "You have to enable Disable Routes option."))
      + '</disableroutes><gateway type="TextField"/>')
case("DependConstraint is checked when its own field changes", wg,
     "<disableroutes>1</disableroutes><gateway>10.0.0.1</gateway>", [{"disableroutes": "0"}])
case("DependConstraint is not checked when only the other field changes", wg,
     "<disableroutes>0</disableroutes><gateway></gateway>", [{"gateway": "10.0.0.1"}])
case("DependConstraint without a message",
     '<a type="TextField">' + cons(c("check001", "DependConstraint", add("b", "nope", "b"))) + '</a><b type="TextField"/>',
     "<a>1</a><b>1</b>", [{"a": "0"}])

# ---- SetConstraint (Kea match_data)
kea_set = ('<match_code type="TextField"/><match_data type="TextField">'
           + cons(c("check001", "SetConstraint", add("match_code"),
                    "Match code and match data must either both be set or left empty."))
           + '</match_data>')
for value in ["", "0"]:
    case(f"SetConstraint match_data={json.dumps(value)}", kea_set,
         "<match_code>x</match_code><match_data>y</match_data>", [{"match_data": value}])

# ---- SetIfConstraint (Firewall\Alias, Firewall\Filter, Monit)
alias = ('<type type="OptionField"><OptionValues><host>Host(s)</host><dynipv6host>Dynamic IPv6 Host</dynipv6host>'
         '</OptionValues></type><interface type="TextField">'
         + cons(c("check001", "SetIfConstraint", "<field>type</field><check>dynipv6host</check>",
                  "IPv6 Dynamic Host require an interface to track."))
         + '</interface>')
case("SetIfConstraint on the field that is cleared", alias,
     "<type>dynipv6host</type><interface>lan</interface>", [{"interface": ""}])
case("SetIfConstraint is not checked when only the compared field changes", alias,
     "<type>host</type><interface></interface>", [{"type": "dynipv6host"}])
filt = ('<destination_net type="TextField">'
        + cons(c("check001", "SetIfConstraint", "<field>trackif</field>",
                 "A value is required when not using a track interface."))
        + '</destination_net><trackif type="TextField">'
        + cons("<check001><reference>destination_net.check001</reference></check001>") + '</trackif>')
case("SetIfConstraint without check, referenced from the other field", filt,
     "<destination_net>1.2.3.4</destination_net><trackif>lan</trackif>",
     [{"destination_net": "", "trackif": ""}], [None, "rule."])
monit = ('<httpdEnabled type="BooleanField"/><httpdPassword type="TextField">'
         + cons(c("check001", "SetIfConstraint", "<field>httpdEnabled</field><check>1</check>", "A value is required."))
         + '</httpdPassword>')
for value in ["", "0", "secret"]:
    case(f"SetIfConstraint httpdPassword={json.dumps(value)}", monit,
         "<httpdEnabled>1</httpdEnabled><httpdPassword>x</httpdPassword>", [{"httpdPassword": value}])

# ---- SingleSelectConstraint (TrafficShaper, Dnsmasq)
def shaper(extra=""):
    return ('<codel_enable type="BooleanField"><Required>Y</Required>'
            + cons(c("check001", "SingleSelectConstraint", extra + "<addFields><pie_enable>pie_enable</pie_enable></addFields>",
                     "CoDel and PIE can not be combined."))
            + '</codel_enable><pie_enable type="BooleanField"><Required>Y</Required></pie_enable>')
case("SingleSelectConstraint both selected", shaper(), "<codel_enable>0</codel_enable><pie_enable>0</pie_enable>",
     [{"codel_enable": "1", "pie_enable": "1"}])
case("SingleSelectConstraint one selected", shaper(), "<codel_enable>0</codel_enable><pie_enable>1</pie_enable>",
     [{"codel_enable": "1", "pie_enable": "0"}])
for value in ["Y", "N"]:
    case(f"SingleSelectConstraint none selected with isRequired {value}",
         shaper(f"<isRequired>{value}</isRequired>"), "<codel_enable>1</codel_enable><pie_enable>0</pie_enable>",
         [{"codel_enable": "0"}])
case("SingleSelectConstraint none selected", shaper(), "<codel_enable>1</codel_enable><pie_enable>0</pie_enable>",
     [{"codel_enable": "0"}])

# ---- AllOrNoneConstraint (no core model uses it)
aon = ('<a type="TextField">' + cons(c("check001", "AllOrNoneConstraint", add("b", "c", "missing"), "All or none."))
       + '</a><b type="TextField"/><c type="TextField"/>')
case("AllOrNoneConstraint some set", aon, "<a>x</a><b>x</b><c>x</c>", [{"a": "y", "b": ""}])
case("AllOrNoneConstraint none set", aon, "<a>x</a><b></b><c></c>", [{"a": "0"}])
case("AllOrNoneConstraint only the other field changes", aon, "<a>x</a><b>x</b><c>x</c>", [{"b": ""}])

# ---- References
ipsec = ('<ident type="TextField"><Required>Y</Required>'
         + cons(c("check001", "UniqueConstraint", add("remote_ident"), "Another entry with the same identifier already exists."))
         + '</ident><remote_ident type="TextField">' + cons("<reference>ident.check001</reference>") + '</remote_ident>')
x, cfg = items("preSharedKey", ipsec, [(U1, {"ident": "a", "remote_ident": "r1"}), (U2, {"ident": "a", "remote_ident": "r2"})])
case("Reference written straight under Constraints is ignored", x, cfg,
     [{"preSharedKeys": {"preSharedKey": {U2: {"remote_ident": "r1"}}}}])
refs = ('<a type="TextField">' + cons(
            c("check001", "DependConstraint", add("b"), "a depends on b."),
            "<check002><reference>b.check001</reference></check002>") + '</a>'
        '<b type="TextField">' + cons(
            "<check001><reference>a.check001</reference></check001>",
            "<check002><reference>a.check001</reference><type>DependConstraint</type></check002>",
            "<check003><reference>nope.check001</reference></check003>",
            "<check004><reference>a.check001.x</reference></check004>",
            "<check005><reference>a.nope</reference></check005>",
            "<check006><reference>a.check002</reference></check006>",
            "<check007><reference>0</reference><type>DependConstraint</type><addFields><f>a</f></addFields></check007>",
            c("check008", "NoSuchConstraint", msg="unknown"),
            c("check009", "BaseConstraint", msg="abstract"),
            c("check010", "dependconstraint", add("a"), "lower case")) + '</b>')
case("Reference forms", refs, "<a>x</a><b>x</b>", [{"a": "", "b": "y"}])
case("Reference to a field that did not change", refs, "<a></a><b>x</b>", [{"b": "y"}])

lower = '<x type="TextField">' + cons(c("check001", "dependconstraint", add("y"), "lower")) + '</x><y type="TextField"/>'
case("Reference type names in lower case before the class is loaded", lower, "<x>a</x><y>b</y>", [{"x": ""}])
loaded = ('<x type="TextField">' + cons(c("check001", "DependConstraint", add("y"), "proper")) + '</x>'
          '<z type="TextField">' + cons(c("check001", "dependconstraint", add("y"), "lower")) + '</z><y type="TextField"/>')
case("Known difference: a lower case type after its class is loaded", loaded, "<x>a</x><z>a</z><y>b</y>",
     [{"x": "", "z": ""}])

# ---- Validators through a model, and the order of messages
vals = ('<text type="TextField"><Mask>/^[a-z]+$/</Mask><ValidationMessage>Lower case only.</ValidationMessage></text>'
        '<number type="IntegerField"><MinimumValue>1</MinimumValue><MaximumValue>10</MaximumValue></number>'
        '<numeric type="NumericField"/>'
        '<url type="UrlField"/>'
        '<option type="OptionField"><OptionValues><a>A</a></OptionValues></option>'
        '<required type="TextField"><Required>Y</Required></required>')
case("Validators of each kind", vals,
     "<text>a</text><number>1</number><numeric>1</numeric><url>http://a</url><option>a</option><required>x</required>",
     [{"text": "A1", "number": "11", "numeric": "x", "url": "nope", "option": "b", "required": ""}], [None, "golden."])
order = ('<a type="TextField">' + cons("<check001><reference>c.check001</reference></check001>") + '</a>'
         '<b type="TextField"><Mask>/^x$/</Mask></b>'
         '<c type="TextField"><Required>Y</Required><Mask>/^x$/</Mask>'
         + cons(c("check001", "DependConstraint", add("a"), "c depends on a.")) + '</c>')
case("Messages are grouped by the field they report on", order, "<a></a><b>x</b><c>x</c>",
     [{"a": "1", "b": "y", "c": ""}], [None, ""])

# ---- Changed-only validation
stored = '<f type="TextField"><Mask>/^ok/</Mask></f><g type="TextField"/>'
case("Unchanged invalid stored values do not block a save", stored, "<f>bad</f><g>old</g>", [{"g": "new"}])
case("Unchanged after being set back to the stored value", stored, "<f>bad</f><g>old</g>",
     [{"f": "worse"}, {"f": "bad"}])
x, cfg = items("category", category, [(U1, {"name": "a", "auto": "0"}), (U2, {"name": "a", "auto": "0"})])
case("Unchanged duplicates show only in a full validation", x, cfg,
     [{"categorys": {"category": {U1: {"auto": "1"}}}}], [f"categorys.category.{U1}", "category"])

json.dump(cases, sys.stdout, indent=1, ensure_ascii=False)
print()
