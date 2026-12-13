# Changelog on the package site Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The package site leads with what changed. It shows the newest release's notes,
then how to update, then every earlier release folded. All of it is built from a
`CHANGELOG.md` that the GitHub releases also take their notes from.

**Architecture:**
- **`CHANGELOG.md`** at the repo root is the one source.
  - `tools/package/notes.sh <version>` prints one release's section. `gh release create`
    takes its notes from that.
  - `tools/package/site.mjs` renders the page from the file. Node is already used by the
    tools, and nothing is added.
- **`publish.sh`** writes the page in place of its inline `index.html`.

**Tech Stack:** POSIX sh, Node 26 (built-ins only: `node:fs`, `node:test`), and static HTML
and CSS.

**Spec:** `docs/superpowers/specs/2026-12-13-pkg-site-changelog-design.md` (Stephen approved it
on 2026-12-13, with layout A, "release notes first, one column").

**When:** after design pass step 4 is finished. This plan doesn't touch step 4's files.

## Global Constraints

- **Nothing fetched from another site.** No fonts, scripts or styles. The only link out is
  the repo at `https://github.com/stephencox/ferrowall`.
- **The page reads fully without JavaScript.** The copy button is the only script; without
  it, the command is still selectable text.
- **The site and the GitHub release can't differ.** Both come from the same
  `CHANGELOG.md` section.
- **No new npm package.** Never `npm ci` or `npm install`. Use Node built-ins only.
- **Every character** of `CHANGELOG.md` text in the page is HTML-escaped. Markup comes only
  from the renderer's own constructs.
- **Constructs** (the subset the notes use):
  - paragraphs (lines joined until a blank line);
  - a line that is only `**text**`, as a subheading;
  - `- ` list items, with wrapped lines indented by two spaces;
  - `` `code` ``;
  - `**bold**` inside a line.
- **Section heading:** `## <version> (<YYYY-MM-DD>)`. The next non-blank line is the summary,
  in italics: `_<one sentence>_`.
- **Look:**
  - a system font stack, and a measure of about 70 characters;
  - light and dark from `prefers-color-scheme`;
  - no sideways scroll at 390 px (a long command scrolls inside its own box).
- **Publishing.** `publish.sh` force-pushes `gh-pages` only with Stephen's OK. This plan
  never runs it; the last task prepares it and asks.
- **Commits:**
  - `git -c user.name="Stephen Cox" -c user.email="stephencoxmail@gmail.com" commit`;
  - the message ends `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`;
  - stage explicit paths.
- **Tests** are `node --test tools/package/test/` (as `tools/ci-local.sh` runs them) and
  `sh tools/package/test_notes.sh`. Biome and shellcheck stay clean, with no disable
  comments.

## Review Focus

1. **Notes with `<`, `&`, `"` or a backtick inside bold** (for example
   ``**`a<b`**``) render as text, never as markup. Test: Task 2's "escapes every character".
2. **A list item whose wrapped line holds `- `** (a dash mid-sentence) stays one item.
   Test: Task 2's "a wrapped line is part of its item".
3. **A version that is a prefix of another** (`0.4.0` against `0.4.01`, `1.0` against
   `1.0.1`): `notes.sh 0.4.0` prints only 0.4.0's section. Test: Task 1's prefix case.
4. **A release with no notes body**, only its summary, still renders as a folded entry and
   doesn't break the page. Test: Task 2's "a summary-only release".
5. **A CHANGELOG with one release only:** no "Earlier releases" heading over an empty list.
   Test: Task 2's "one release".

---

### Task 1: `CHANGELOG.md`, `notes.sh`, and the release routine

**Files:**
- Create: `CHANGELOG.md`, `tools/package/notes.sh`, `tools/package/test_notes.sh`.
- Modify:
  - `tools/package/README.md`: a row in the scripts table for `notes.sh`, and a new first step
    in "Building a release's package": "Add the release's section to `CHANGELOG.md` in the
    Release commit."
  - Its last step gains: "then `gh release create <tag> --notes-file <(sh
    tools/package/notes.sh <version>)` … with both distfiles". Write the notes to a file under
    `build/` if process substitution doesn't suit `sh`.
  - `tools/ci-local.sh`: runs `test_notes.sh` beside `test_distfiles.sh`.

**Interfaces:**
- Produces:
  - `CHANGELOG.md`: a one-line intro ("What changed in each ferrowall release, newest first.
    The same notes are on each GitHub release."), then the sections, newest first, in the
    heading and summary form Global Constraints gives.
  - `sh tools/package/notes.sh <version>` prints the body of that section to stdout, from
    the summary line up to the next `## ` heading. It has no trailing blank lines, and the
    heading itself is not included. Exit codes: 2 for an unknown version, with
    `notes: no <version> in CHANGELOG.md` on stderr; 2 with usage when there is no argument.
    `CHANGELOG` overrides the file path, for the tests.

- [ ] **Step 1: Seed `CHANGELOG.md`.**
  - Copy every release's notes verbatim from GitHub:
    `GH_TOKEN=$(gh auth token -u stephencox) gh release view v<version> -R stephencox/ferrowall --json body,publishedAt`
    for 0.4.0, 0.3.1, 0.3.0, 0.2.1, 0.2.0, 0.1.1 and 0.1.0.
  - The date is `publishedAt` in Pacific/Auckland, as `YYYY-MM-DD`.
  - Write each summary yourself: one sentence saying what the release is for a person running
    it. For example, 0.4.0: "_Design pass step 3: every page works on a phone._"
  - Change none of the notes' words.
- [ ] **Step 2: Write the failing test**, `test_notes.sh`, in the `check`/`ok`/`not ok` style
  of `test_history.sh`, against a fixture written to a temp dir with sections `1.0.1`, `1.0`
  and `0.9`:
  - `notes.sh 1.0` prints exactly the summary and body of `1.0`. It doesn't include `1.0.1`'s
    text, the `## ` line, or trailing blank lines.
  - `notes.sh 0.9` (the last section) prints through the end of the file.
  - `notes.sh 2.0` exits 2.
  - `notes.sh` with no argument exits 2.
  - Against the real file: `notes.sh 0.4.0` is byte-identical to the v0.4.0 GitHub release
    body, compared with trailing whitespace stripped. It is skipped, and says so, when `gh`
    has no `stephencox` token.
- [ ] **Step 3:** Run `sh tools/package/test_notes.sh`. Expected: `not ok` lines (no
  `notes.sh`).
- [ ] **Step 4: Implement `notes.sh`** with `awk` and an exact heading match: `## <version> (`
  is the start.
- [ ] **Step 5:** Run `sh tools/package/test_notes.sh` and shellcheck on both scripts.
  Expected: every line `ok`, shellcheck clean.
- [ ] **Step 6: Commit**: "Changelog: CHANGELOG.md, notes.sh, release notes from it".

### Task 2: The page (`site.mjs`)

**Files:**
- Create: `tools/package/site.mjs`, `tools/package/test/site.test.mjs`.
- Modify:
  - `tools/package/publish.sh`: its inline `index.html` heredoc is replaced by
    `node "$HERE/site.mjs" "$ROOT/CHANGELOG.md" > "$WORK/index.html"`.
  - `tools/package/README.md`: the `publish.sh` row says the page is built from
    `CHANGELOG.md`.

**Interfaces:**
- Consumes: `CHANGELOG.md`'s form (Task 1).
- Produces, from `site.mjs` (ESM):
  - `parseChangelog(text: string): { version, date, summary, body }[]`, newest first, where
    `body` is the Markdown after the summary;
  - `renderMarkdown(text: string): string`, the subset to HTML;
  - `renderPage(releases): string`, the whole document;
  - run as `node site.mjs <changelog>`, it prints the page.
- **The page, top to bottom** (spec, "The page"):
  1. A header: "ferrowall packages", then the latest version and date. The OPNsense version
     is taken from the newest body's first sentence (`verified against OPNsense <x>`) when it
     is there, and left out when it isn't. Then a link to the repo.
  2. An "Update" box:
     - `pkg upgrade ferrowall` in a `<pre>`, with a copy `<button>` that the inline script
       adds;
     - then: "Update OPNsense first, then ferrowall: a release is verified against one
       OPNsense release."
  3. The newest release: an `<h2>` with version and date, the summary, then its rendered
     body.
  4. "Earlier releases" (`<h2>`): one `<details>` per release. Its `<summary>` holds version,
     date and summary line, and it opens to the rendered body.
  5. "First install": a `<details>` holding the six commands from `publish.sh`'s current page
     and its sentences, unchanged ("Then open `https://<box>:8443`. The stock GUI is
     untouched.").
- `<html lang="en">`, a meta viewport, and one inline `<style>`. The only script is the copy
  button's, inline. The `<title>` is "ferrowall packages".

- [ ] **Step 1: Write the failing tests** in `site.test.mjs`:
  - "a bold line is a subheading": `**On a phone**` gives `<h3>On a phone</h3>`.
  - "a wrapped line is part of its item": `- one\n  two - three\n- four` gives two `<li>`,
    the first `one two - three`.
  - "inline code and bold": `` use `pkg` and **this** `` gives `<code>pkg</code>` and
    `<strong>this</strong>`.
  - "escapes every character": `` **`a<b & "c"`** `` gives `&lt;`, `&amp;` and `&quot;`,
    with no raw `<b`.
  - "parse": a three-release fixture gives three entries with version, date, summary and
    body, newest first.
  - "the newest is open, the rest fold": `renderPage` puts the first release outside any
    `<details>`, and every other one in its own `<details>` whose `<summary>` holds its
    version and summary.
  - "one release": no "Earlier releases" heading.
  - "a summary-only release": a release with an empty body renders as a `<details>` with its
    summary, and there is no empty `<ul>`/`<p>`.
  - "update and install": the page contains `pkg upgrade ferrowall`, the "Update OPNsense
    first" sentence, and a `<details>` containing all six install commands.
  - "nothing from elsewhere": no `<link`, no `src=`, no `@import`, and no `http` except
    `https://github.com/stephencox/ferrowall` and the
    `https://stephencox.github.io/ferrowall-pkg/` URLs in the install commands.
  - "the real changelog renders": `renderPage(parseChangelog(<CHANGELOG.md>))` gives seven
    releases, with 0.4.0 open.
- [ ] **Step 2:** Run `node --test tools/package/test/`. Expected: FAIL (no `site.mjs`).
- [ ] **Step 3: Implement `site.mjs`**, then the `publish.sh` change. The CSS covers:
  - the system font stack;
  - `max-width: 70ch`;
  - colours from `prefers-color-scheme` custom properties;
  - `pre` with `overflow-x: auto`;
  - `details` with a visible marker.
- [ ] **Step 4:** Run `node --test tools/package/test/`, then Biome on `tools/package` and
  shellcheck on `publish.sh`. Expected: PASS, clean.
- [ ] **Step 5: Commit**: "Package site: the changelog page, built from CHANGELOG.md".

### Task 3: Look at it, then ask to publish (controller)

- [ ] **Step 1:** Render the page to a scratch file with
  `node tools/package/site.mjs CHANGELOG.md > <scratch>/index.html`.
- [ ] **Step 2:** Screenshot it with Playwright from `tools/parity` (a helper script under
  `tools/parity/out/tmp/`) at 1440 and 390, in light and dark, closed and with one earlier
  release opened. Look at all eight. Check that there is no sideways scroll at 390, and that
  the copy button works.
- [ ] **Step 3:** Show Stephen the shots in the visual companion, or give the paths. Then ask:
  "publish the package site with the new page?" Publishing is `publish.sh`, which needs
  `build/repo/` from the last release; the routine is in `tools/package/README.md` step 5.
  After his yes, check the served `index.html` matches the local file.
