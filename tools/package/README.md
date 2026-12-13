# Packaging

The `www/ferrowall` FreeBSD port (`port/`) and the scripts that build, test and publish its
package. Everything that needs FreeBSD runs in a build VM on this laptop; the throwaway
OPNsense VM (`~/vm/opn-26.7/scratch.sh`) is where the package is installed and tested.

## The scripts

| Script | What it does |
|---|---|
| `test_port.sh` | The port checked without FreeBSD: its version is Cargo's, every helper is installed and listed, the rc script parses, configd's actions run it (with `errors:no`, so "not running" and "not bound" reach the caller), `distinfo` names the version's distfiles, `ferrowall.pub` is a public key, and no private key is tracked. Runs in `ci-local.sh`. |
| `distfiles.sh <tag> <dir>` | The tag's two distfiles, made reproducibly: the source (`git archive`) and the built UI. Prints their `SHA256` lines. |
| `test_distfiles.sh` | `distfiles.sh` is reproducible, its source is the tag's, and an unknown tag fails. Runs in `ci-local.sh`. |
| `buildvm.sh start\|stop\|login\|run\|status` | The FreeBSD 15.1 build VM (`~/vm/freebsd-build`, 6 GiB, six cores), driven through its serial console (`serial.mjs`; a command longer than the console takes is sent in short lines, and runs only when they all arrived intact). It won't start while an OPNsense VM runs or with under 8 GiB available. |
| `poudriere-setup.sh` | Run once in the build VM: poudriere, the `151amd64` jail, the ports tree and the `ferrowall` overlay. |
| `build.sh <tag> [sums]` | The package built by `poudriere bulk` in the VM and copied to `build/pkg/`. With `sums`, regenerates `port/Makefile.crates` and `port/distinfo` instead (about an hour). |
| `test_install.sh [package]` | The package on the throwaway, reset and started: it installs, configd starts it, the guard trusts the box, a taken port fails the start, it starts at boot when enabled (the throwaway reboots), a reinstall restarts it, removal leaves no service or action, a `pkg upgrade` from the published package (`build/repo/`, or a second argument) restarts it, a removal and a later install leave it stopped, and `config.xml` is unchanged. |
| `make-key.sh` | Once, by Stephen: the repository's signing key (RSA 4096) made in the build VM, which it never leaves. Its public half is `ferrowall.pub`. |
| `repo.sh` | `build/pkg/` signed into a repository in the build VM (`pkg repo` with that key), copied back to `build/repo/`. |
| `test_repo.sh` | The signed repository on the throwaway, from a `file://` copy with `ferrowall.conf`: pkg installs from it, and refuses each catalog with a byte changed and a copy signed with another key. pkg exits 0 even when it refuses a signature, so the test looks at what it imported. |
| `publish.sh` | `build/repo/`, `ferrowall.pub`, `ferrowall.conf` and an index page (the changelog, built from `CHANGELOG.md` by `site.mjs`) force-pushed as the one commit of `stephencox/ferrowall-pkg`'s `gh-pages`. Stephen approves each publish. |
| `test_history.sh` | No token, private key or lab secret anywhere in the repository's history, except the test keys `known-test-keys.txt` lists. It never prints a value. Runs in `ci-local.sh`. |
| `notes.sh <version>` | That release's notes from `CHANGELOG.md` on stdout: the summary and body of its `## <version> (date)` section, without the heading. Exit 2 for an unknown version. |
| `test_notes.sh` | `notes.sh` prints one section only, the last section through the end, exits 2 for an unknown version or no argument, and (where `gh` has a `stephencox` token) 0.4.0's notes match the GitHub release. Runs in `ci-local.sh`. |

## Building a release's package

1. Add the release's section to `CHANGELOG.md` in the Release commit. The site renders a small
   Markdown subset: paragraphs, `**bold**` lines and `## Name` lines as subheadings, `- ` lists
   (wrapped or nested lines indented by two spaces), `` `code` `` and `**bold**`. Anything else
   shows as literal text on the site.
2. Tag the release, then `sh tools/package/build.sh <tag> sums` if the crates changed, and
   commit `port/Makefile.crates` and `port/distinfo`.
3. `sh tools/package/buildvm.sh start`, then `sh tools/package/build.sh <tag>`. The package
   lands in `build/pkg/`.
4. `sh tools/package/buildvm.sh stop`; the throwaway needs the memory. Then
   `sh ~/vm/opn-26.7/scratch.sh reset && sh ~/vm/opn-26.7/scratch.sh start`, and
   `sh tools/package/test_install.sh`: every check ok.
5. `sh tools/package/buildvm.sh start` and `sh tools/package/repo.sh`; stop the VM, then on a
   reset throwaway `sh tools/package/test_repo.sh`: both checks ok.
6. `sh ~/vm/opn-26.7/scratch.sh reset`, then `sh tools/package/notes.sh <version> > build/notes.md`
   (a cheap check that the section exists). With Stephen's OK: `git push origin <tag>`, then
   `GH_TOKEN=$(gh auth token -u stephencox) gh release create <tag> -R stephencox/ferrowall --verify-tag --title "ferrowall <version>" --notes-file build/notes.md`
   with both distfiles, then `sh tools/package/publish.sh`. The release comes before the site, as
   earlier releases did; `--verify-tag` stops `gh` making the tag from the default branch's head.
