# Test data

Everything here is input for the tests, or output recorded from OPNsense 26.7.10 by
`tools/goldens/record.sh`. None of it is read outside the tests. The recorders run OPNsense's
models against `xml/lab.in.xml`, whose keys are redacted, and refuse to write a file that
holds a private key; `tests/secrets.rs` checks every file here for one.

- `xml/lab.in.xml`: the lab VM's `config.xml`. The private key of its self-signed GUI
  certificate is replaced with `REDACTED`. The `root` password hash is for the lab's test
  login.
- `xml/factory.in.xml`: OPNsense's factory `/usr/local/etc/config.xml`.
- `xml/firewall_lab.xml`: the firewall sections `tools/goldens/firewall_seed.sh` made through
  the stock GUI on the throwaway VM (aliases of each type, a category, a group, MVC and legacy
  rules referring to them), as its config.xml has them. Tests that need them put each into
  `lab.in.xml` in its place (`firewall_seed.sh combine` does the same for the recorders);
  `lab.in.xml` itself stays as the other recordings were made from it.
- `xml/edge.in.xml`: hand-written cases for the formatter (entities, CDATA, comments,
  non-ASCII text, blank text, attributes with quotes and newlines).
- `xml/*.php.xml`: each input as `Config::__toString()` writes it.
- `xml/nonchars.php.xml`: the factory config with U+FFFE and U+FFFF set in a text and an
  attribute, as `Config::__toString()` writes it.
- `models/OPNsense/Firewall/static_aliases/core.json`: the static aliases Firewall's
  DynamicAliases read beside the models.
- `models/`: every model XML with a `<mount>` under OPNsense 26.7.10's
  `/usr/local/opnsense/mvc/app/models/OPNsense` (62 files, same layout).
- `goldens/fields.cases.json`: field cases, each a model `<items>` snippet, a stored
  section and a `setNodes()` input; `goldens/fields.php.json` is what PHP did with each.
- `goldens/models.php.json`: what each core model's own PHP class did with the lab config.
- `goldens/validate.cases.json`: validation cases, each a model `<items>` snippet, a stored
  section and the `setNodes()` inputs applied in turn; `goldens/validate.php.json` is how PHP
  validated each.
- `goldens/strnatcasecmp.cases.json` and `.php.json`: string pairs and PHP's order for them.
- `goldens/firewall_refs.json`: where the firewall lab's aliases, category and group are
  used, and the config after renaming each, as OPNsense's Alias, Category and Group models
  answer (`tools/goldens/firewall_refs.php`, run by `record.sh php`).
- `system/`: the VM's `/etc/protocols`, `/etc/services` and
  `/usr/local/opnsense/contrib/iana/tzdata-iso3166.tab`, which `ProtocolField`,
  `IPPortField` and `CountryField` read.
- `configd/`: what configd printed on the throwaway VM for the actions the field cases and
  core models use (`record.sh configd`). The tests' backend answers from these files.
