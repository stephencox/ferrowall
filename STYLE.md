# Style

ferrowall is read by people who know OPNsense. Every rule here exists so that one of them can
open any file, find the PHP it corresponds to, and check it.

## Layout mirrors OPNsense

- An API controller `mvc/app/controllers/OPNsense/<Module>/Api/<Name>Controller.php` has its
  Rust twin at `crates/ferrowall-api/src/<module>/<name>.rs`. Module and controller names are
  in snake case: `Api/SourceNatController.php` in `Firewall` becomes `firewall/source_nat.rs`.
- A legacy page `www/<page>.php` is one module named after the page, for example
  `www/firewall_nat_out.php` becomes `legacy/firewall_nat_out.rs`.
- Model code lives in `crates/ferrowall-model`. A model `mvc/app/models/OPNsense/<Module>/<Name>.php`
  with its own validation has a file named after it.

## Routing

Requests are routed by one table of `(module, controller, action)` to handler, matching
OPNsense's `/api/<module>/<controller>/<action>` scheme. Handlers don't parse paths themselves.

## Names

- Use OPNsense's own terms: the model, field, controller and action names from the PHP.
- Never name something after how the work was done. Words such as `gap`, `probe`, `whole`,
  `fixture`, `f1` or `g1` don't belong in names.
- Name tests for the behaviour they check, for example
  `save_keeps_the_stored_model_version`, not for the batch of work they arrived with.

## Comments

- Say why, not what. Don't restate the code.
- When code matches a PHP behaviour, cite the file and function, for example
  ``// BaseModel::serializeToConfig(): the stored version is written back, never the model's.``
- No narration of the work's history ("now", "previously", "fixed"). Git holds the history.

## Formatting and lints

- `cargo fmt` and `prettier` at their defaults. CI checks both.
- Clippy runs with `-D warnings`, plus `too_many_lines` (100) and `cognitive_complexity` (25).
- Meet a lint by restructuring the code. `#[allow]` and lint-disable comments are not used,
  anywhere.
- `#![forbid(unsafe_code)]` in every crate.

## Data

- The server never answers with recorded or sample data. Recorded PHP responses and config
  files live only under a crate's `testdata/`, used by tests.

## Before an area lands

A reviewer with no context reads the area's diff and reports:
- duplicated helpers and dead code;
- comments that over-explain;
- defensive code for cases that can't happen;
- anything an OPNsense maintainer would flag.

The findings are fixed before the commit. The area's parity sets and pages must match the
stock GUI (see `tools/parity`).
