# Golden files

The tests in `crates/ferrowall-model` compare against output recorded from OPNsense's own PHP
classes. `record.sh` produces it on the throwaway VM (`~/vm/opn-26.7/scratch.sh start`, SSH on
port 10122), never on the reference VM: it replaces that VM's `/conf/config.xml` while it
records.

    sh tools/goldens/record.sh xml

| Case | Input | What PHP records |
|------|-------|------------------|
| `xml` | `testdata/xml/*.in.xml` | the file as `Config::__toString()` writes it |

Recorded on OPNsense 26.7 (PHP 8.5.8). ferrowall never runs these scripts; they exist so
anyone can re-record the golden files and see where they came from.
