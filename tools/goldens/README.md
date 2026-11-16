# Golden files

The tests in `crates/ferrowall-model` compare against output recorded from OPNsense's own PHP
classes. `record.sh` produces it on the throwaway VM (`~/vm/opn-26.7/scratch.sh start`, SSH on
port 10122), never on the reference VM: it replaces that VM's `/conf/config.xml` while it
records.

    sh tools/goldens/record.sh xml|fields|php|configd

| Case | Input | What PHP records |
|------|-------|------------------|
| `xml` | `testdata/xml/*.in.xml` | the file as `Config::__toString()` writes it |
| `fields` | `testdata/goldens/fields.cases.json` | per case, a one-off model's `getNodes()`, changed fields, `performValidation()` and `toXML()` (`fields.php`) |
| `php` | `testdata/goldens/strnatcasecmp.cases.json` | `strnatcasecmp()` of each pair |
| `configd` | the actions in `record_configd()` | `configctl <action>`, into `testdata/configd/` |

`fields.php` builds a one-off model class for each case, so OPNsense's own `BaseModel`
creates, configures and loads every field. A case may also replace whole root sections
(`document`) for the fields that list interfaces, certificates or VIPs; the config is
changed in memory only. Each case runs in its own PHP process, because field classes cache
their option lists in static properties. Generated
uuids and `uniqid()` values are replaced by `<uuid>` and `<uniqid>`.

Recorded on OPNsense 26.7 (PHP 8.5.8). ferrowall never runs these scripts; they exist so
anyone can re-record the golden files and see where they came from.
