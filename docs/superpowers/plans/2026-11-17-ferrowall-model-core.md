# ferrowall Model Core Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `ferrowall-model` reads, validates and writes `config.xml` exactly as OPNsense's
`Config` and `BaseModel` do. It has every base field type and constraint. Each piece is
proven against output recorded from the stock PHP on the throwaway VM.

**Architecture:**
- **Four layers in one crate:**
  - the XML document (`xml.rs`);
  - the config file and its save path (`config.rs`, `syslog.rs`);
  - model definitions parsed from OPNsense's model XML (`definition.rs`);
  - the live model: fields, validation and serialisation (`model.rs`, `fields/`,
    `validation/`, `constraints/`).
- **One Rust file per PHP class:** `FieldTypes/NetworkField.php` becomes
  `fields/network_field.rs`, and `Constraints/UniqueConstraint.php` becomes
  `constraints/unique_constraint.rs`.
- **The model is built from the model XML at runtime**, never from a generated copy.
- **Golden files:** a small PHP recorder in `tools/goldens/` runs OPNsense's own classes on the
  throwaway VM and writes the golden files the tests compare against.

**Tech Stack:**
- Rust 1.100, edition 2021;
- `quick-xml` 0.37, `serde_json` 1 (`preserve_order`), `regex` 1, `fancy-regex` 0.14 (PCRE
  masks), `uuid` 1 (v4), `thiserror` 2;
- `std::fs::File::lock` and `lock_shared` for `flock`.
- Golden files come from PHP 8.5.8 on OPNsense 26.7.

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 2 of
`docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`.

## Global Constraints

- Everything in the Groundwork plan's Global Constraints applies: no `unsafe`, no `#[allow]`,
  the names, the commit author and trailer, pushes as `stephencox`, and the reference VM rules.
- Work happens in `~/code/ferrowall` on `rebuild`. The reference tree (`crates/opn-model` on
  `reference`) may be read for ideas. Nothing is copied from it without being re-read against
  the PHP.
- **The PHP is the authority.** Each task names the PHP files it matches. To read them, fetch
  them read-only from the reference VM:
  `ssh -p 10022 root@127.0.0.1 'tar cf - -C /usr/local/opnsense/mvc/app models library' | tar xf - -C <scratch>`.
  The guest shell is csh, so pipe multi-line scripts into `sh`.
- **Golden files:**
  - They are recorded only on the throwaway VM (`sh ~/vm/opn-26.7/scratch.sh start`, which
    needs 6 GiB `MemAvailable`; SSH on 10122).
  - The recorder may change that VM's `/conf/config.xml` freely. `scratch.sh reset` restores
    it.
  - The reference VM is not written to in this plan.
- **Repo contents:**
  - OPNsense files appear in the repo only under `crates/ferrowall-model/testdata/`. They are
    model XML and recorded output, never PHP.
  - Before recording, the content of every `<prv>`, `<privkey>` and `<key>` element in the
    throwaway's `config.xml` is set to `REDACTED`, so no lab key reaches the repo.
- Messages are OPNsense's English msgids. Translating them belongs with the UI language
  setting (UI shell plan), not here.
- **Stephen reads the core pieces before they land** (spec, How the rebuild works). Tasks 2,
  7 and 8 stop before their commit step so he can read the diff. Anything he can't follow is
  rewritten before the commit.
- `ferrowall-model` does no network I/O. The two field types that need configd use the
  `Backend` trait (Task 6). Its socket client is in the Server foundation plan.

## Review Focus

1. **A save racing the PHP GUI or a crash mid-save.** PHP writes `config.xml` in place under
   `flock(LOCK_EX)` on the same file; rename-into-place would break every PHP process holding
   the old inode. Rust must take the same lock and write in place, and a save must block while
   another process holds the lock. Pinned in Task 2 Step 1
   (`save_waits_for_a_held_config_lock`).
2. **Text the formatter could change:**
   - non-ASCII text;
   - entities (`&amp;`, `&quot;`, `&#13;`);
   - CDATA, comments;
   - attributes holding quotes;
   - empty elements;
   - elements with both text and children.

   Every case must come out byte for byte as PHP's `Config::__toString()` writes it, or a
   no-op save changes the file. Pinned in Task 1 Step 1 (`edge.xml` golden).
3. **Array items without a `uuid`, and empty legacy tags.** PHP gives the first a fresh uuid
   and writes it back. It skips the second, and when an array is empty it adds one virtual item
   that is never written. Pinned in Task 7 Step 2.
4. **Changed-only validation.** An invalid value already stored must not block saving a
   different field. A field set back to its loaded value counts as unchanged.
   `validateFullModel` checks everything. Pinned in Task 7 Step 1.
5. **A model whose field class is not ported yet.**
   - It must fail to load, naming the class (`class OPNsense\Firewall\FieldTypes\AliasField
     missing`), exactly as PHP's `getFieldObject()` would.
   - It must never be kept as plain text, because a text fallback would save unvalidated data.

   Pinned in Task 7 Step 2 (`models_with_unported_fields_name_the_class`).

---

### Task 1: Golden recorder and the XML document

**Files:**
- Create: `tools/goldens/README.md`, `tools/goldens/record.sh`, `tools/goldens/format.php`
- Create: `crates/ferrowall-model/src/xml.rs`
- Modify: `crates/ferrowall-model/src/lib.rs`, `crates/ferrowall-model/Cargo.toml`
- Create: `crates/ferrowall-model/testdata/README.md`
- Create: `crates/ferrowall-model/testdata/xml/{lab,factory,edge}.in.xml` and `{lab,factory,edge}.php.xml`
- Test: `crates/ferrowall-model/tests/xml.rs`

**Interfaces:**
- Produces:
  - `pub struct Document { pub root: Element }`;
  - `Document::parse(&str) -> Result<Document, Error>` with `LIBXML_NOBLANKS` behaviour, so
    whitespace-only text between elements is dropped;
  - `Document::to_xml(&self) -> String`, byte-identical to `Config::__toString()`;
  - `pub struct Element { pub name: String, pub attributes: Vec<(String, String)>, pub children: Vec<Node> }`
    and `pub enum Node { Element(Element), Text(String), CData(String), Comment(String) }`;
  - `Element::{child, child_mut, children_named, text, set_text, attr, set_attr, append_element}`;
  - `Document::find(&self, mount: &str) -> Vec<&Element>` and
    `Document::find_or_create(&mut self, mount: &str) -> &mut Element`, for `/a/b` from the
    root and `//a/b` anywhere, as the model's xpath queries use them;
  - `pub enum Error { Xml(String), Model(String), Io(std::io::Error), Validation(String) }`.
- `record.sh <case>` runs on the host. It copies inputs to the throwaway VM (port 10122),
  runs the PHP there and copies outputs back. Later tasks add cases to it.

- [ ] **Step 1: Record the formatting golden files**
  - `format.php` loads each input with `simplexml_load_string(..., LIBXML_NOBLANKS)` and
    prints it through the same DOMDocument steps as `Config::__toString()`.
  - Better still, if `record.sh` can install the input as `/conf/config.xml` and print
    `(string)OPNsense\Core\Config::getInstance()` through
    `/usr/local/opnsense/mvc/script/load_phalcon.php`, use that and drop `format.php`.
    OPNsense's own code is the better witness.
  - **Inputs:**
    - `lab.in.xml`: the throwaway's redacted `config.xml`;
    - `factory.in.xml`: `/usr/local/etc/config.xml`;
    - `edge.in.xml`, hand-written with every case in Review Focus 2, plus an XML declaration
      with `encoding="UTF-8"` and a root not named `opnsense`.
- [ ] **Step 2: Write the failing tests**
  - `formats_like_config_tostring` (one per input): `Document::parse(in).to_xml()` equals
    the `.php.xml` file.
  - `formatting_is_stable`: parsing the PHP output and writing it again changes nothing.
  - `find_matches_rooted_and_descendant_mounts`: `/system/firmware` and `//OPNsense/cron` on
    `lab.in.xml`.
- [ ] **Step 3: Run them.** Expected: they fail to compile, because `xml` doesn't exist.
- [ ] **Step 4: Implement `xml.rs`.**
  - Formatting follows libxml2's `xmlSaveFormat`:
    - two-space indent;
    - an element holding any text node is written inline;
    - empty elements are written `<x/>`;
    - `&`, `<` and `>` are escaped in text, and `"` too in attributes;
    - `\r` is written `&#13;`;
    - the declaration is always `<?xml version="1.0"?>`;
    - the root is renamed `opnsense`, as `__toString()` does.
  - The golden files decide every case this list misses.
- [ ] **Step 5: Run `cargo test -p ferrowall-model`.** Expected: all pass. Also run
  `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check`, both clean.
- [ ] **Step 6: Commit.** Message: "Model: the config.xml document, written as
  Config::__toString() writes it". The body names the three golden files and that they were
  recorded with PHP 8.5.8 on OPNsense 26.7.

### Task 2: The config file and its save path

**Files:**
- Create: `crates/ferrowall-model/src/config.rs`, `crates/ferrowall-model/src/syslog.rs`
- Create: `crates/ferrowall-model/examples/config_save.rs`
- Test: `crates/ferrowall-model/tests/config.rs`

**Interfaces:**
- Consumes: `Document` (Task 1).
- Produces:
  - `pub struct Config { path: PathBuf, file: File, pub document: Document }`;
  - `Config::open(path: &Path) -> Result<Config, Error>`. It loads under a shared lock: first
    a non-blocking try, then a blocking one, as `loadFromStream()` does. An empty file gives
    `Error::Xml("empty file")`, an unparsable one `Error::Xml("invalid config xml")`;
  - unlike `Config::init()`, `open` never restores a backup or the factory config when the
    file is broken. It returns the error. The boot scripts and the PHP GUI already do that
    restore, and two programs restoring at once could overwrite each other;
  - `Config::lock(&mut self) -> Result<(), Error>` re-reads under the exclusive lock, and
    `unlock(&mut self)` releases it (`Config::lock()`, `unlock()`);
  - `Config::save(&mut self, revision: &Revision) -> Result<PathBuf, Error>` returns the
    backup file;
  - `pub struct Revision { pub username: String, pub description: String, pub extra: Vec<(String, String)> }`,
    filled by the caller. The Server foundation plan fills it from the session, as
    `getRevisionContext()` does;
  - `Config::backups(&self) -> Vec<PathBuf>`, newest first;
  - `pub fn log(facility: Facility, severity: Severity, ident: &str, message: &str)` in
    `syslog.rs`, written to `/var/run/log`.

- [ ] **Step 1: Write the failing tests**, all in a temp dir:
  - `save_writes_the_revision_block`: the `<revision>` children are, in order,
    - `username`;
    - `description`;
    - the extras;
    - `time`, as `%0.2f` seconds.

    An old `<revision>` is emptied and refilled in place, not moved.
  - `save_keeps_the_file_mode_and_inode`: after a save, `config.xml` is mode 0640 and has the
    inode it had before (written in place, never renamed).
  - `save_writes_a_backup`: `backup/config-<time>.xml` exists, mode 0640, in a directory of
    mode 0750, holding exactly the saved bytes. `<time>` is the `microtime(true)` float as PHP
    prints it.
  - `backups_beyond_backupcount_are_removed`: with `<system><backupcount>3</backupcount>`
    and five old backups, three remain, the newest. With no `backupcount` the limit is 100.
  - `save_waits_for_a_held_config_lock`: another handle holds `flock(LOCK_EX)`, so `save`
    blocks until it is released.
  - `open_refuses_an_empty_or_broken_file`: both errors above, and the file is left as it was.
- [ ] **Step 2: Run them.** Expected: they fail to compile.
- [ ] **Step 3: Implement `config.rs` and `syslog.rs`.**
  - `save()` follows `Config::save()`:
    1. take `LOCK_EX` on the open handle;
    2. `chmod 0640`;
    3. truncate, write `to_xml()` and flush;
    4. write the backup with the same timestamp. If the name is taken, add the suffix
       `_<nanoseconds>`;
    5. send two log lines. The audit line uses ident `audit` and `LOG_AUTH`, notice:
       `user <username> changed configuration to <backup> in <description-uri> <description>`.
       The config-event line uses ident `config` and `LOG_LOCAL5`, info:
       `config-event: new_config <backup>`. configd's syshook watches for the second;
    6. unlock;
    7. clean up old backups.
  - Syslog messages are RFC 3164 datagrams in the form FreeBSD's `syslog(3)` sends, so
    `syslogd` files them as PHP's lines are filed.
- [ ] **Step 4: Run the tests.** Expected: all pass.
- [ ] **Step 5: Live check on the throwaway VM.**
  1. Build `examples/config_save.rs` for `x86_64-unknown-freebsd`, with linker
     `~/vm/bin/freebsd-cc`. It opens `/conf/config.xml`, saves it unchanged with username
     `root@127.0.0.1` and description `/api/core/model/test made changes`, and prints the
     backup path.
  2. Run it on the throwaway.
  3. Expected:
     - `config.xml` differs from before only inside `<revision>`;
     - `/var/log/audit/latest.log` has the audit line, in the same form as a PHP save's line
       (make one PHP save from the throwaway's GUI to compare);
     - `/var/log/configd/latest.log` shows the syshook config event ran.
- [ ] **Step 6: Commit.** Message: "Model: Config::save(), in place under flock, with revision,
  backup and config-event". The body lists the live check.

### Task 3: Model definitions

**Files:**
- Create: `crates/ferrowall-model/src/definition.rs`
- Create: `crates/ferrowall-model/testdata/models/` (every `*.xml` under
  `/usr/local/opnsense/mvc/app/models/OPNsense` that has a `<mount>`: 59 files, same layout)
- Test: `crates/ferrowall-model/tests/definition.rs`

**Interfaces:**
- Produces:
  - `pub struct ModelDefinition { pub class: String, pub mount: Mount, pub version: Option<String>, pub description: Option<String>, pub migration_prefix: Option<String>, pub items: Vec<NodeDefinition> }`;
  - `pub enum Mount { Rooted(String), Descendant(String), LegacyMapper(String), Volatile }`,
    for `/a/b`, `//a/b`, a mount ending in `+` that doesn't start with `//`, and `:memory:`;
  - `pub struct NodeDefinition { pub name: String, pub class: String, pub volatile: bool, pub setters: Vec<(String, OptionData)>, pub children: Vec<NodeDefinition> }`;
  - `pub enum OptionData { Text(String), Map(Vec<(String, OptionData)>) }`, as
    `parseOptionData()` builds it: a `value` attribute replaces the key, and key order is
    kept;
  - `ModelDefinition::load(models_dir: &Path, class: &str) -> Result<ModelDefinition, Error>`,
    where `class` is `OPNsense\Cron\Cron`. The file is `models_dir/OPNsense/Cron/Cron.xml`;
  - `ModelDefinition::all(models_dir: &Path) -> Vec<String>`, the class of every model with a
    mount.

- [ ] **Step 1: Write the failing tests**
  - `field_classes_resolve_like_get_field_object`:
    - `.\AliasField` in `OPNsense\Firewall\Alias` gives
      `OPNsense\Firewall\FieldTypes\AliasField`;
    - `TextField` gives `OPNsense\Base\FieldTypes\TextField`;
    - a node without a type gives `OPNsense\Base\FieldTypes\ContainerField`;
    - a fully qualified class is kept.
  - `mounts_parse_into_their_four_kinds`: `Cron` is `Descendant("//OPNsense/cron")`,
    `Auth\Priv` is `Volatile`, and one legacy mapper from the testdata is `LegacyMapper`.
  - `option_values_keep_order_and_value_attributes`: an `OptionValues` with
    `<x value="1">One</x>` gives key `1`.
  - `description_whitespace_collapses`: as `trim(preg_replace('/\s+/', ' ', …))`.
  - `all_59_core_models_parse`: every testdata model parses, and `all()` returns 59 classes.
- [ ] **Step 2: Run them.** Expected: they fail to compile.
- [ ] **Step 3: Implement `definition.rs`.**
  - It keeps every setter. In Task 4, `FieldType::configure` returns `false` for a setter
    its PHP class doesn't have, and that setter is dropped, as PHP's `hasMethod` check drops
    it.
  - The `volatile="true"` attribute is read.
- [ ] **Step 4: Run the tests.** Expected: all pass.
- [ ] **Step 5: Commit.** Message: "Model: parse OPNsense model XML as BaseModel reads it".

### Task 4: The field engine, the validators, and the text and number field types

**Files:**
- Create: `crates/ferrowall-model/src/fields/mod.rs` (the `Field` state and the `FieldType`
  trait, from `BaseField.php`), `container_field.rs`, `array_field.rs`, `text_field.rs`,
  `strict_text_field.rs`, `description_field.rs`, `update_only_text_field.rs`,
  `base64_field.rs`, `boolean_field.rs`, `integer_field.rs`, `numeric_field.rs`,
  `email_field.rs`, `url_field.rs`, `json_field.rs`, `unique_id_field.rs`,
  `auto_number_field.rs`
- Create in `crates/ferrowall-model/src/validation/`: `mod.rs` (from `Validation.php` and
  `BaseValidator.php`), `presence_of.rs`, `regex.rs`, `min_max_validator.rs`, `numericality.rs`,
  `integer_validator.rs`, `url.rs`, `callback_validator.rs`
- Create: `crates/ferrowall-model/src/php.rs` (`strnatcasecmp` and the `zend_sort` order that
  `sortedBy()` relies on)
- Create: `tools/goldens/fields.php` and `crates/ferrowall-model/testdata/goldens/fields/*.json`
- Test: `crates/ferrowall-model/tests/fields.rs`

**Interfaces:**
- Consumes: `NodeDefinition` and `OptionData` (Task 3).
- Produces:
  - `pub struct Field`, which holds what every `BaseField` holds:
    - `reference` and `tag`;
    - `value`, `initial`, `default` and `required`;
    - `change_case` and the validation message;
    - `attributes`, `is_virtual` and `is_volatile`;
    - `kind: Box<dyn FieldType>`, and `children` for containers.
  - `pub trait FieldType: Send + Sync`, with one method per `BaseField` method a subclass
    overrides:
    - `configure(&mut self, setter: &str, data: &OptionData) -> bool`;
    - `set_value(&self, field: &mut Field, value: &str)`;
    - `node_data(&self, field: &Field, ctx: &Context) -> serde_json::Value`;
    - `description(&self, field: &Field, ctx: &Context) -> String`;
    - `validators(&self, field: &Field, ctx: &Context) -> Vec<Validator>`;
    - `is_changed(&self, field: &Field) -> bool`;
    - `post_load(&self, field: &mut Field)`.
  - `pub struct Message { pub field: String, pub message: String }`, and
    `pub enum Validator`, one variant per PHP validator class. Task 8 adds
    `Constraint(Box<dyn Constraint>)`. `validation::run(&[(String, Vec<Validator>, String)]) -> Vec<Message>`
    takes (reference, validators, value) and follows `Validation::validate()`;
  - `pub fn field_type(class: &str) -> Option<Box<dyn FieldType>>`, a match on the full PHP
    class name. Later tasks and area plans add arms to it.
  - `pub struct Context<'a>`. This task gives it `document: &'a Document`, and Tasks 5 and 6
    add their fields.
  - `Field::{value, set_value, is_changed, mark_unchanged, apply_default}`, matching
    `BaseField`.
  - `ArrayField`:
    - `add(uuid: Option<&str>) -> &mut Field`, `del(uuid) -> bool`;
    - `sorted_by(fields: &[&str], descending: bool) -> Vec<&Field>`, which uses
      `strnatcasecmp` under `zend_sort`, so equal keys keep PHP's order;
    - `iterate_items()`;
    - the template node, and `is_changed()` (true when an item was added or removed).
- [ ] **Step 1: Record the golden files.**
  - `fields.php` takes a list of cases: class, setters (as model XML), stored value and new
    value. For each case it builds the field the way `BaseModel::getFieldObject()` does and
    records:
    - `getNodeData()` and `getDescription()`;
    - `isFieldChanged()`;
    - the messages from validating the value with the field's own validators;
    - the stored value after `normalizeValue()`.
  - Cases are written for each class in this task:
    - required and empty;
    - the default;
    - `ChangeCase`;
    - masks with `%s`;
    - `Min` and `Max` at the edges;
    - non-ASCII;
    - `0` versus empty;
    - `UniqueId` keeping a stored id;
    - `AutoNumber` filling from siblings;
    - `UpdateOnlyText` writing blank.
- [ ] **Step 2: Write the failing test** `field_matches_php_for_<class>`, one per class. It
  loads the case file and compares every recorded value. Also write
  `array_sorted_by_keeps_php_order_for_equal_keys` (a golden from `sortedBy()`) and
  `strnatcasecmp_matches_php` (a golden of 200 pairs, including leading zeros, mixed case and
  spaces).
- [ ] **Step 3: Run them.** Expected: they fail to compile.
- [ ] **Step 4: Implement the engine, the 7 validators and the 15 field files.** The
  `Constraints` setter is kept on the field as `OptionData`, and Task 8 builds the
  constraints from it.
  - Each file's top comment names its PHP file.
  - Masks are compiled with `fancy-regex`. A mask that `fancy-regex` can't compile fails the
    model load with that error, and is never skipped.
- [ ] **Step 5: Run the tests.** Expected: all pass.
- [ ] **Step 6: Commit.** Message: "Model: field engine and text/number field types, checked
  against BaseField". The body lists the case count.

### Task 5: List, set and network field types

**Files:**
- Create in `crates/ferrowall-model/src/fields/`:
  - `base_list_field.rs`, `base_set_field.rs`, `option_field.rs`, `csv_list_field.rs`;
  - `hostname_field.rs`, `mac_address_field.rs`, `network_field.rs`, `ip_port_field.rs`,
    `port_field.rs`, `protocol_field.rs`, `country_field.rs`.
- Modify: `crates/ferrowall-model/src/fields/mod.rs` (registry arms, and `Context` gains
  `system: &'a SystemFiles`)
- Modify: `tools/goldens/fields.php` cases, golden files
- Test: `crates/ferrowall-model/tests/fields.rs`

**Interfaces:**
- Produces:
  - `pub struct SystemFiles { pub protocols: PathBuf, pub countries: PathBuf }`. These are the
    files `ProtocolField` and `CountryField` read: `/etc/protocols`, and the country list that
    `CountryField.php` opens (read its path from the PHP). `SystemFiles::installed()` gives
    the paths on OPNsense.
  - List fields give `node_data` as `{key: {"value": label, "selected": 0|1}}` in option
    order, as `BaseListField::getNodeData()` does.
- [ ] **Step 1: Record the golden files.** Cases per class:
  - single and `Multiple`;
  - an unknown option;
  - `BlankDesc`;
  - option groups;
  - `OptionValues` sorting;
  - for `NetworkField`: v4, v6, `NetmaskRequired`, `NetmaskAllowed`, `AddressFamily`,
    `WildcardEnabled`, `FieldSeparator` lists, and `any`;
  - `HostnameField` with each setter;
  - `PortField` with `EnableWellKnown`, `EnableRanges` and aliases;
  - `IPPortField` with and without a port;
  - `MacAddressField` separators;
  - `CSVListField` with masks per item;
  - `ProtocolField`'s first entries;
  - `CountryField` with `AddInverted`.

  The VM's `/etc/protocols` and country file are copied to `testdata/system/` for the tests.
- [ ] **Step 2: Write the failing tests** `field_matches_php_for_<class>`, one per class.
- [ ] **Step 3: Run them.** Expected: they fail with no registry arm.
- [ ] **Step 4: Implement the 11 files.**
- [ ] **Step 5: Run the tests.** Expected: all pass.
- [ ] **Step 6: Commit.** Message: "Model: list, set and network field types, checked against
  their PHP classes".

### Task 6: Fields that read the config or configd

**Files:**
- Create in `crates/ferrowall-model/src/fields/`:
  - `interface_field.rs`, `certificate_field.rs`, `auth_group_field.rs`,
    `authentication_server_field.rs`;
  - `network_alias_field.rs`, `virtual_ip_field.rs`, `legacy_link_field.rs`;
  - `configd_actions_field.rs`, `json_key_value_store_field.rs`.

  `ModelRelationField` needs a loaded model, so it is in Task 7.
- Create: `crates/ferrowall-model/src/backend.rs`
- Modify: `fields/mod.rs`, plus `tools/goldens/fields.php` cases and golden files
- Test: `crates/ferrowall-model/tests/fields.rs`

**Interfaces:**
- Produces:
  - `pub trait Backend { fn configd_run(&self, action: &str) -> Result<String, Error>; }`, the
    one call these two fields make (`Backend::configdRun()`). The Server foundation plan
    implements it over configd's socket. Tests use a struct that answers from recorded configd
    output in `testdata/configd/`.
  - `Context` gains `backend: &'a dyn Backend`.
- [ ] **Step 1: Record the golden files.**
  - Same recorder, run against the redacted lab config.
  - **Cases:**
    - interfaces with `AllowDynamic` 0, 1 and 2, `AddParentDevices` and `filters`;
    - certificates by `Type`;
    - groups;
    - `AuthenticationServerField` with `filters`;
    - aliases;
    - VIPs by type;
    - a `LegacyLinkField` source;
    - `ConfigdActionsField` with `filters`;
    - `JsonKeyValueStoreField` with `ConfigdPopulateAct` and `SourceFile`.
  - Record the configd output each case used (`configctl <action>`) into `testdata/configd/`.
- [ ] **Step 2: Write the failing tests** `field_matches_php_for_<class>`, one per class. Also
  write `configd_failure_is_an_error_not_an_empty_list`: when the backend answers `Err`, the
  model load fails with that error. It never shows an empty list.
- [ ] **Step 3: Run them.** Expected: they fail.
- [ ] **Step 4: Implement the 9 files and `backend.rs`.** Option lists are computed once per
  `Context`, as the PHP classes cache them statically per request.
- [ ] **Step 5: Run the tests.** Expected: all pass.
- [ ] **Step 6: Commit.** Message: "Model: field types that read config, related models and
  configd".

### Task 7: The live model, from load to serializeToConfig

**Files:**
- Create:
  - `crates/ferrowall-model/src/model.rs` and `crates/ferrowall-model/src/hooks.rs`;
  - `crates/ferrowall-model/src/fields/model_relation_field.rs`;
  - `tools/goldens/models.php`;
  - `crates/ferrowall-model/testdata/goldens/models/<Module>/<Name>.json`.
- Modify:
  - `crates/ferrowall-model/src/fields/mod.rs`, where `Context` gains
    `models: &'a dyn ModelSource`;
  - `crates/ferrowall-model/examples/config_save.rs`;
  - `crates/ferrowall-model/src/lib.rs`, for the public API and crate docs.
- Test: `crates/ferrowall-model/tests/models.rs`

**Interfaces:**
- Consumes: Tasks 1–6.
- Produces:
  - `pub struct Model`, and
    `Model::load(def: &ModelDefinition, document: &Document, ctx: &Context) -> Result<Model, Error>`.
    `load` follows `BaseModel::__construct()`:
    - an unknown field class fails with `class <name> missing`;
    - xml attributes are copied to the field;
    - empty array nodes are skipped;
    - a missing uuid gets a fresh one, and `Model::missing_uuids()` reports it;
    - an empty array gets one virtual item;
    - the stored `version` is kept, or `0.0.0` when the section is missing;
    - `eventPostLoading()` runs.
  - `Model::{get_nodes, get_node_content}(&self, ctx) -> serde_json::Value`, with the
    `%key` description entries in PHP's positions.
  - `Model::get_flat_nodes()` and `Model::get_node_by_reference(&str) -> Option<&Field>`.
  - `Model::set_nodes(&mut self, data: &serde_json::Value) -> Result<(), Error>`, with PHP's
    two errors: "Invalid input type for {key}: expected a list" and "…: expected a single
    value".
  - `Model::to_xml(&self, now: f64) -> Element`:
    - the `version` attribute is the stored one;
    - `persisted_at` is `%0.2f` of `now`;
    - `description` is written when set;
    - volatile models and legacy mappers get no attributes.
  - `Model::perform_validation(&self, ctx: &Context, full: bool) -> Vec<Message>`, from
    `BaseModel::performValidation()`. Only changed fields are checked unless `full` is set.
  - `Model::validate(&self, ctx, source: Option<&str>, target: &str, full: bool) -> Vec<(String, String)>`,
    from `BaseModel::validate()`, including the reference renaming.
  - `Model::serialize_to_config(&self, document: &mut Document, ctx: &Context, full: bool, disable_validation: bool) -> Result<bool, Error>`:
    - validation messages become `Error::Validation`, one line each in the form
      `[<class>:<field>] <message>{<value>}`;
    - a volatile model returns `false`;
    - a rooted or descendant mount replaces its node;
    - a legacy mapper merges in place, as `internalSerializeToConfig()` does.
  - `pub trait ModelSource { fn load(&self, class: &str, ctx: &Context) -> Result<Model, Error>; }`
    and `pub struct InstalledModels { pub dir: PathBuf }`, which implements it.
    `ModelRelationField` uses it.
  - `pub trait ModelHooks`, with defaults that do nothing, for model classes that override
    `BaseModel` methods (`performValidation`, `init`, `serializeToConfig`).
    `pub fn hooks(class: &str) -> Option<Box<dyn ModelHooks>>` has no arms yet: area plans add
    one per PHP model class they port.

- [ ] **Step 1: Record the golden files.**
  - `models.php` loads every class in `ModelDefinition::all()` against the redacted lab
    config.
  - For each model it records `getNodes()`, `getNodeContent()` and `toXML()`, with
    `persisted_at` replaced by `<now>`.
  - For each model with an array, it also records the `config.xml` section after
    `setNodes()` adds one item and `serializeToConfig()` runs.
  - A model whose load throws gets its exception message recorded.
  - It also records `ModelRelationField` cases across two models, with `display` and
    `filters`, into the field golden files.
  - Expected: 27 models load. 32 throw, each with its message recorded.
- [ ] **Step 2: Write the failing tests:**
  - `model_matches_php_for_<Module>_<Name>`, for each of the 27 models with only base field
    types;
  - `models_with_unported_fields_name_the_class`: each of the other 32 fails to load with
    PHP's error text. The list is in the test, so an area plan that ports a field type must
    move that model across, and this test fails until it does;
  - `field_matches_php_for_ModelRelationField`;
  - `array_items_without_uuid_get_one_and_keep_it`;
  - `empty_legacy_tags_are_skipped`;
  - `an_empty_array_writes_no_virtual_item`;
  - `legacy_mapper_merge_keeps_positions`, with a model of `//system/user+` style on the lab
    config;
  - `serialize_keeps_the_stored_model_version`;
  - `volatile_models_never_reach_the_document`;
  - `set_nodes_rejects_a_list_for_a_value_and_a_value_for_a_list`.
- [ ] **Step 3: Run them.** Expected: they fail to compile.
- [ ] **Step 4: Implement `model.rs`, `hooks.rs` and `model_relation_field.rs`.**
  - Of the 27 models, some have a PHP class that overrides `performValidation`: Firmware,
    InitialSetup, DHCRelay, Netflow, VxLan, Monit, Route, Syslog, TrafficShaper and
    Trust\General. Those overrides belong to their area plans. Their golden tests here compare
    load, `getNodes()`, `toXML()` and serialisation only, and the test lists them by name.
  - Constraint setters stay unbuilt until Task 8, so this commit's validation runs the field
    validators only. Its message says so.
- [ ] **Step 5: Run `cargo test --workspace`, clippy and fmt.** Expected: all pass and both are
  clean.
- [ ] **Step 6: Round trip on the throwaway VM.**
  - `examples/config_save.rs --model <class>` loads the model, serialises it unchanged and
    saves.
  - Run it for each of the 27.
  - Expected: after each run, `config.xml` differs from before only in `<revision>` and that
    model's `persisted_at`. Then `scratch.sh reset`.
- [ ] **Step 7: Commit.** Message: "Model: BaseModel load, getNodes, setNodes, toXML and
  serializeToConfig for the 27 base-type core models". The body notes that constraints follow
  in the next commit, and lists the round trip.

### Task 8: Constraints and changed-only validation

**Files:**
- Create in `crates/ferrowall-model/src/constraints/`:
  - `mod.rs`, from `BaseConstraint.php`;
  - `all_or_none_constraint.rs`, `compared_to_field_constraint.rs`, `depend_constraint.rs`;
  - `set_constraint.rs`, `set_if_constraint.rs`, `single_select_constraint.rs`,
    `unique_constraint.rs`.
- Create: `tools/goldens/validate.php` and `testdata/goldens/validate/*.json`
- Modify: `crates/ferrowall-model/src/validation/mod.rs` (the `Constraint` variant),
  `fields/mod.rs` (build constraints from the setter), `README.md` (Status)
- Test: `crates/ferrowall-model/tests/validate.rs`

**Interfaces:**
- Consumes: `Model`, `Field`, `Validator` and `Message` (Tasks 4 and 7).
- Produces:
  - `pub trait Constraint { fn target(&self) -> &str; fn validate(&self, model: &Model, field: &Field) -> Option<String>; }`.
    A constraint reports on the reference of its `node` option, as `performValidation()`
    routes it.
  - Constraints are built from each field's `Constraints` setter the way
    `BaseField::getConstraintValidators()` does: a `reference` to a named constraint
    elsewhere in the model, or one inline, with its class resolved like field classes.

- [ ] **Step 1: Record the golden files.** `validate.php` loads a model, applies a list of
  `setNodes()` inputs and records `performValidation(false)`, `performValidation(true)` and
  `validate('a.b', 'c')`. **Cases:**
  - each constraint, with options as the core models use them;
  - each validator through a model;
  - several messages for one field (the last is kept, as PHP's `$result[$fieldnm]` does);
  - a stored invalid value with another field changed;
  - a field set back to its stored value;
  - a full validation of the same model.
- [ ] **Step 2: Write the failing tests:**
  - `validation_matches_php_for_<case>`;
  - `unchanged_invalid_values_do_not_block_a_save`;
  - `a_field_set_back_to_its_value_is_unchanged`;
  - `full_validation_checks_stored_values`.
- [ ] **Step 3: Run them.** Expected: the constraint cases fail.
- [ ] **Step 4: Implement the 8 constraint files** and connect them in `fields/mod.rs`.
- [ ] **Step 5: Run `cargo test --workspace`, clippy and fmt.** Expected: all pass, including
  every Task 7 golden file. Both checks are clean.
- [ ] **Step 6: Update `README.md` Status** with one line: the model layer loads, validates and
  saves the 27 core models that use only base field types, matching PHP. It names the 32 that
  wait on their area's field types.
- [ ] **Step 7: Commit.** Message: "Model: constraints and changed-only validation, checked
  against BaseModel::performValidation()". Then push `rebuild` and confirm CI's three jobs
  are green.
