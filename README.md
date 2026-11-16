# ferrowall

ferrowall is a web GUI for OPNsense. It is a Rust server and a React UI that offer the same
pages, settings and actions as the stock OPNsense GUI. It runs beside the stock GUI rather than
replacing it, and it uses OPNsense's own backend to apply changes: configd, `pluginctl`, the rc
scripts and the model migrations. It reads OPNsense's menu, form and model definitions from the
system it runs on.

## Status

The code is being rebuilt, one OPNsense area at a time, into a history that can be reviewed
commit by commit. The earlier, complete tree is on the `reference` branch (tag
`reference-2026-11-16`). There, 230 of the 231 navigable pages of the OPNsense 26.7 GUI match the
stock GUI in this branch's parity tool (`tools/parity`), and 311 of 314 API calls answer the
same. The differences are bugs in the reference: the firmware Updates tab starts an audit after
its own check, and three API answers differ in type. This branch fixes them, and matches every
page and call, before it replaces `main`.

## Building

```
cargo build --release
cargo test --workspace
```

## How this was built

> ferrowall was written with substantial help from an AI coding assistant (Claude, by
> Anthropic), under the direction and review of its maintainer. Every page is checked
> against the stock OPNsense GUI on a test system with the parity tool in `tools/parity`,
> and the maintainer reads and answers for every line. Commits made with that help carry a
> `Co-Authored-By` trailer.

## Licence

BSD 2-Clause; see `LICENSE`. OPNsense is a registered trademark of Deciso B.V. ferrowall is
not affiliated with or endorsed by the OPNsense project or Deciso.

Maintainer: Stephen Cox <stephencoxmail@gmail.com>
