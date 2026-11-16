# Comparison harness

These are the scripts used to check the Rust port against the stock OPNsense 26.7 GUI on the
test VM. The stock PHP GUI is at `127.0.0.1:10440`, the Rust port at `127.0.0.1:10443`, and guest
SSH at `127.0.0.1:10022`. The `root` / `opnsense` login is the test VM's only. Scratch output goes
to `$WORK` (default `/tmp/opn-compare`).

## Screens (`chrome/`), run through Chrome MCP

- `install4.js` stores the page-signature function (`sig4.js`) in `localStorage.cmpsig2`.
  `install-php.js` / `install-rust.js` and `drv-*.js` install the driver `cmpdrv(from, to)`;
  `patch4-6*.js` are the later driver/signature fixes (iframe `cmpSink`, start mark,
  per-page waits `cmpWaitFor`).
- `collector.py` listens on `127.0.0.1:12900` and appends each signature to a JSONL file.
- `compare4.py <sigs.jsonl>` pairs PHP and Rust signatures per page (`pages.json`) and reports
  differences. `compare_neg.py` is the negative control: it must flag deliberately altered pages.
- `report-final4.txt` is the last result: 231/231 navigable pages match.

## API (`api/`)

- `sidebyside.mjs <out> <calls.json>` sends each call to PHP (session + CSRF) and to Rust
  (bearer), then writes `out/{php,rust}/<n>.json`. `diff.py <out>` compares them, reading
  `<out>/calls.json`.
- `oneside.mjs <out> <calls.json> php|rust` runs one side only, so config.xml can be captured
  between runs (`confsec.sh <xpath>...`). This is how the no-op save check (`sets/noop.json`)
  was done.
- `sets/*.json` are the call sets. Saves in `fwset`, `nat` and `noop` write config. Compare
  `/conf/config.xml` against a verified copy afterwards, ignoring `revision` and `persisted_at`.
- `deploy-installed.sh` copies `target/x86_64-unknown-freebsd/release/opn-api` and `ui/dist` to
  `/usr/local/opn-rs` on the guest and restarts it. Build the binary with
  `CARGO_TARGET_X86_64_UNKNOWN_FREEBSD_LINKER=<freebsd cc wrapper> cargo build --release --target x86_64-unknown-freebsd -p opn-api`.
