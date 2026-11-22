# Golden files

The tests in `crates/ferrowall-model` compare against output recorded from OPNsense's own PHP
classes. `record.sh` produces it on the throwaway VM (`~/vm/opn-26.7/scratch.sh start`, SSH on
port 10122), never on the reference VM: it replaces that VM's `/conf/config.xml` while it
records.

    sh tools/goldens/record.sh xml|fields|php|openvpn|configd|models|validate|gettext

| Case | Input | What PHP records |
|------|-------|------------------|
| `xml` | `testdata/xml/*.in.xml` | the file as `Config::__toString()` writes it, and U+FFFE/U+FFFF set through SimpleXML (`nonchars.php.xml`) |
| `fields` | `testdata/goldens/fields.cases.json` | per case, a one-off model's `getNodes()`, changed fields, `performValidation()` and `toXML()` (`fields.php`) |
| `php` | `testdata/goldens/strnatcasecmp.cases.json` | `strnatcasecmp()` of each pair |
| `configd` | the actions in `record_configd()` | `configctl -- <action>`, into `testdata/configd/` |
| `models` | every class in `testdata/models/` | per core model, `getNodes()`, `getNodeContent()`, `toXML()`, full validation and the section `serializeToConfig()` writes, unchanged and after adding an item (`models.php`) |
| `validate` | `testdata/goldens/validate.cases.json` | per case, a one-off model's changed fields, `performValidation()` changed-only and full, and `validate()` (`validate.php`) |
| `openvpn` | `testdata/xml/openvpn_lab.xml` in `lab.in.xml`, `testdata/goldens/openvpn_rules.cases.json` | the OpenVPN model's `getInstanceById()` over the lab and legacy sections, and per case its `performValidation()` and the instance's vpnid (`openvpn_rules.php`, one process per case) |
| `gettext` | the installed menus, forms, models and field types | `gettext()` in German for every msgid the ported code translates (`gettext.php`), and the German catalog cut down to those msgids (`testdata/locale/`) |

`fields` and `validate` record each case twice: in English, and in German as
`ControllerRoot::setLang()` sets it up (`*.de_DE.php.json`), for the texts PHP translates.

The model recorders (`fields`, `validate`, `models`) install `testdata/xml/lab.in.xml`, the lab
config with its keys redacted, as the VM's config for their session, and put the VM's own
config back afterwards. Every file a recorder writes is checked for private keys and
OpenVPN static keys; one that holds any is deleted and recording stops.

`openvpn_seed.sh` makes the OpenVPN lab on the throwaway through the stock API (a CA and
certificates, a local user, a static key, a server, a client of it, a disabled tap server, an
override and an export preset) and records its sections into `testdata/xml/openvpn_lab.xml`
with every secret masked as `masked-key`. The unmasked sections go to
`~/vm/opn-26.7/openvpn_lab.private.xml`, outside the repository, for `openvpn_seed.sh lab` to
put back after a reset, so the lab's uuids and refids stay the same.

`fields.php` builds a one-off model class for each case, so OPNsense's own `BaseModel`
creates, configures and loads every field. A case may also replace whole root sections
(`document`) for the fields that list interfaces, certificates or VIPs, and add further
one-off models (`models`) for relations between models; the config is
changed in memory only. Each case runs in its own PHP process, because field classes cache
their option lists in static properties. Generated
uuids and `uniqid()` values are replaced by `<uuid>` and `<uniqid>`.

`validate.php` works the same way, applying each of a case's `setNodes()` inputs in turn; its
cases use fixed uuids, so nothing is replaced. `validate_cases.py` writes those cases, with
the constraint definitions the core models use.

Recorded on OPNsense 26.7 (PHP 8.5.8). ferrowall never runs these scripts; they exist so
anyone can re-record the golden files and see where they came from.
