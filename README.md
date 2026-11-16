# opnsense-rs

A Rust and React control plane for OPNsense. It loads model XML, reads and writes the mounted section of `config.xml`, and serves the APIs the UI calls. pf, Unbound, Kea, strongSwan, OpenVPN, WireGuard, and Suricata stay the stock programs. What is done, and what is left, is the checklist in [PORT.md](PORT.md). Tick a box there when that line works in this tree.

## On the test VM

The guest is OPNsense 26.7 installed on a 20 GB virtual disk (UFS) in the `opn-qemu` container: QEMU with 8 GB RAM and 4 CPUs, launch script `/work/boot-opnsense.sh` inside the container (`/work` is the host directory `~/vm/opn-26.7`, disk `opn-disk.qcow2`, with a read-only `golden-2026-11-16.qcow2` copy and its checksums; the container restarts with the host). The FreeBSD cross-linker is `~/vm/bin/freebsd-cc` with the sysroot in `~/vm/freebsd-sysroot`. From this machine the Rust UI is http://127.0.0.1:10443 (plain HTTP, forwarded to guest port 443) and SSH is `-p 10022 root@127.0.0.1`. Sign in as `root` / `opnsense`.

The stock PHP GUI is OPNsense's own web GUI, moved to plain HTTP port 8441 so the Rust API can have 443. Reach it through an SSH tunnel: `ssh -f -N -L 127.0.0.1:10440:127.0.0.1:8441 -p 10022 root@127.0.0.1`, then http://127.0.0.1:10440. configd stays up. The Rust API uses `/conf/config.xml` and `/var/run/configd.socket`, and runs from `/usr/local/opn-rs` (binary `opn-api`, UI in `ui/`). This is not a package and not a drop-in replacement of the PHP GUI.

The setup survives reboots. `tools/guest/` holds it:
- `configure.py`: one-time `config.xml` edits (LAN 10.0.2.15/24, hostname `labgate`, SSH with root password login, web GUI on HTTP 8441).
- `99-opn-rs`: boot hook in `/usr/local/etc/rc.syshook.d/start/`. It adds the default route via 10.0.2.2, relaxes sshd's per-source limits (`sshd-extra.conf`; many automated clients share 10.0.2.2), links `/tmp/restart-opn.sh`, `/tmp/guest-configd.py` and `/tmp/Cron.xml`, starts `memlog.sh`, and starts the Rust API with `restart-opn.sh`.
- `memlog.sh`: writes free memory and the top processes to the serial console every 30 s; read it with `docker logs opn-qemu | grep MEMLOG`.
- `vnc.py`: types on, and screenshots, the VGA console (QEMU VNC at 127.0.0.1:5901) when SSH is not available.

To deploy a new build, copy `target/x86_64-unknown-freebsd/release/opn-api` and `ui/dist` to `/usr/local/opn-rs/` and run `sh /tmp/restart-opn.sh`.

Earlier this VM ran OPNsense in live mode and hung three times under parallel load. The kernel debugger showed processes deadlocked in `unionfs_lock` on the live overlay, not a memory problem; the installed system has no unionfs.

The web UI renders OPNsense's own definitions. `ui/scripts/extract-meta.mjs` reads core's `Menu.xml`, `forms/*.xml`, and model XML from `core-26.7/` (copied from the 26.7 guest's `/usr/local/opnsense/mvc/app`, so the menu and forms are exactly the running version's) into `ui/src/generated/meta.json`: the full menu with its order, the form fields with label, help, type, and advanced flag, and each field's model options, default, required flag, and mask. Run `npm run meta` in `ui/` after updating core. Pages are routed on OPNsense's URLs (`#/ui/cron`, `#/system_general.php`, tabs as `!fragment`), and `ui/src/pages.js` maps each menu URL to the ported feature that answers it. A URL that is not mapped opens a "not ported yet" page; Port: Coverage counts them. On 2026-11-15 every page in the 26.7 menu was mapped. A crawl opened all 166 internal menu pages and every link the UI renders, and found no "not ported" page and no script error. The stock GUI's own links (legacy `*.php` pages, `?id=` edit links and `#search=`-style hash actions) resolve to the page and state the stock GUI shows; see `resolvePage()` in `ui/src/lib/router.js`.

Settings forms and grid dialogs use the matching form XML, so labels, help, dropdown options, headers, and advanced fields are OPNsense's. The legacy System pages, which have no form XML, use the labels in `ui/src/lib/view.js`. Grids take their columns from the dialog's `grid_view`, with search, sort, paging, bulk delete, clone, and enable toggles. A save marks changed fields, checks model masks before posting, and shows the OPNsense apply banner when the page has an apply action. Other parts of the shell: a ⌘K / Ctrl K palette that finds pages and individual settings, an advanced-mode and full-help switch per page, a dashboard with a 5-second load sparkline and widgets you can rearrange, light and dark themes, and a phone layout. Panels whose read is answered from `fixtures/status/` carry a "Sample data" tag. The list is generated from `fixture_status` in `crates/opn-api/src/lib.rs`.

The dashboard's System Information, CPU and load, Interfaces, Traffic, Memory, and Disk widgets are read from this guest. Firewall and Gateways count rows in `config.xml`. Services is a fixture.

Charts follow the stock pages and their API calls:
- Reporting: Traffic polls `traffic/interface` and plots in and out bits per second for each interface, with a Top talkers tab.
- Reporting: Health draws `get_system_health/<item>-<topic>/<granularity>` from the guest's RRD files, with stacking and drag-to-zoom.
- Firewall: Log Files: Overview ranks `firewall/stats` for each grouping.

The chart components are in `ui/src/components/charts.jsx`. Every chart has a legend, a hover tooltip, and a table view. The series colours are a categorical palette checked for colour-vision deficiency, in light and dark. The first UI is kept in `ui-src-before-modern-2026-11-15.tar.gz`, and the guest keeps that build in `/tmp/opn-ui.prev`.

Passwords are checked with PHP `password_verify`, including `$argon2id$` and `$2y$`. A changed password is stored with `password_hash` Argon2id. That needs `/usr/local/bin/php` on `PATH`. The guest that was last exercised is `labgate.internal`.

Serve on the guest:

```
OPNSENSE_MODELS=/usr/local/opnsense/mvc/app/models /tmp/opn-api serve \
  --config /conf/config.xml \
  --model /tmp/Cron.xml \
  --socket /var/run/configd.socket \
  --ui /tmp/opn-ui \
  --listen 0.0.0.0:443
```

## Run locally

From this directory, against the fixture config:

```
cargo run -p opn-api -- serve
```

The API listens on `http://127.0.0.1:12745` and uses `fixtures/config.xml`. Then:

```
cd ui && npm install && npm run dev
```

Open `http://127.0.0.1:5173`. To develop against the test VM instead, start Vite with `OPN_API=http://127.0.0.1:10443 npm run dev`. That pair is for local checks. It is not the guest. `npm run build` writes `ui/dist`, which `opn-api serve --ui ui/dist` can serve itself. A job whose `origin` is not `cron` cannot be deleted, and its command cannot be changed. That rule is copied from `SettingsController`.

`POST /api/cron/service/reconfigure` renders the root crontab next to the config file and writes `cron restart` to the configd socket (`--socket`, or `CONFIGD_SOCKET`, default `/var/run/configd.socket`). The call returns `status: ok` when configd answers without `Execute error` and without `Action not allowed or missing`. A missing socket returns failed, and the crontab file is left untouched. Do not bind `/var/run/configd.socket` on this Linux host.

## What the model engine does

- Parses `<model>` files: mount path, containers, `ArrayField` rows keyed by `uuid`, defaults, required, masks, integer bounds, static option lists.
- Validates `TextField`, `StrictTextField`, `BooleanField`, `DescriptionField`, `IntegerField`, `OptionField`, `EmailField`, `HostnameField`, `PortField`, `NetworkField`, `UrlField`, `MacAddressField`, `NumericField`, `Base64Field`, `CSVListField`, `ProtocolField`, `CountryField`, `IPPortField`, `JsonField`, `JsonAuditField` (stored JSON, same check as `JsonField`), `AutoNumberField`, `UniqueIdField`, `UpdateOnlyTextField`, `LegacyLinkField`, `InterfaceField`, `CertificateField`, `NetworkAliasField`, `ModelRelationField`, `JsonKeyValueStoreField`, `AuthenticationServerField`, `AuthGroupField`, `VirtualIPField`, and `ConfigdActionsField`.
- Checks the core constraint types: `DependConstraint`, `SetConstraint`, `AllOrNoneConstraint`, `SingleSelectConstraint`, `SetIfConstraint`, `ComparedToFieldConstraint`, and `UniqueConstraint`, including one-hop `reference`s. `isEmpty` treats `""` and `"0"` as empty. `isSet` treats only `""` as unset. A flat `<Constraints>` block (the gateway latency checks) is applied as one constraint.
- `UpdateOnlyTextField` round-trips the stored secret and returns blank from the API. An empty write does not replace it. `LegacyLinkField` displays another config path and writes an empty mounted tag. `UniqueIdField` keeps a stored id and generates one for a new item. `AutoNumberField` fills an empty value from sibling rows before save.
- Recognizes the module-specific `.\*Field` classes in the core models. A few still skip a live catalog. Those gaps are listed in [PORT.md](PORT.md). An unknown leaf is stored as text and written back. Protocol names are the FreeBSD list, not a live read of `/etc/protocols`. Country codes are the IANA tzdata `iso3166.tab` list.
- Runs three migration classes before the matching save: Firmware `M1_0_1`, HA `MHA1_0_0` and `MHA1_0_1`, and Tunables `TUN1_0_2`. Other `Migrations/M*.php` classes are not executed.
- `Model::validate` skips catalog membership, so a config round-trips before a catalog is loaded. `Model::validate_with` plus `Catalog::from_document` checks interfaces (filters, dynamic, lagg/vlan parents), certificates, groups, virtual IPs, network aliases, and port aliases. `Catalog::load_relations` indexes other model files for relation uuids. A JSON key store is read from its file when that file exists; configd is not asked to populate it. The authentication `Service` allow-list is not applied.
- Leaves the rest of `config.xml` in place when it rewrites the mounted section.

```
cargo run -p opn-api -- coverage /path/to/opnsense/core/src/opnsense/mvc/app/models
```

prints how many core model files parse, and which field types are validated versus only carried.

Against core `master` checked out on 2026-11-14, that report was: 61 of 61 model files parsed, 1,611 fields validated, 0 carried as text. Every mask in those models compiled. A few module fields still skip a live catalog. Those gaps are listed in [PORT.md](PORT.md).

## Tests

```
cargo test
```
