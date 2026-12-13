# Changelog on the package site (short design)

## Intent

The package site (`https://stephencox.github.io/ferrowall-pkg/`) is for people who already
run ferrowall and want to see what changed (Stephen). Today `tools/package/publish.sh`
writes a bare page with the install commands only. The release notes exist only on the
GitHub releases. This change gives the site a changelog and a better page.

- **Goals:**
  - the newest release's notes are what you see first;
  - how to update, and what to update first, is next to them;
  - every earlier release is one click away;
  - first-install steps are still on the page.
- **Non-goals:**
  - a site generator or theme;
  - search;
  - per-page navigation;
  - analytics.
- **Anti-goals:**
  - anything fetched from another site (fonts, scripts, styles);
  - a page that needs JavaScript to read;
  - notes on the site that differ from the GitHub release's.

## Approaches

1. **`CHANGELOG.md` in the repo, rendered into the page on publish.** Chosen by Stephen.
   - The notes live in the repo and in the source tarball.
   - The site and the GitHub release are made from the same text.
2. **Pull the GitHub releases' notes at publish time.**
   - The notes stay outside the repo.
   - Every publish depends on the GitHub API.
   - An edit to an old release changes the site with no history.
3. **Link to the GitHub releases page.** The cheapest, but the reader leaves the site to
   find what changed.

Layout: A, release notes first, in one column (Stephen). B (a version rail) and C ("since
my version", which needs a script) were not chosen.

## Design

**`CHANGELOG.md`** sits at the repo root, newest release first.
- Each release is a section headed `## <version> (<YYYY-MM-DD>)`.
- The section's first line is a one-sentence summary in italics (my call): it is the line
  a folded release shows.
- Then come the release notes, written in the same plain Markdown the GitHub releases use:
  paragraphs, `**bold**` lines as subheadings, `-` lists with wrapped lines, and `` `code` ``.
- It is seeded from the seven existing GitHub releases, 0.1.0 to 0.4.0, with their notes
  verbatim. I write the summaries.

**The release routine.**
- The Release commit adds the new section.
- `gh release create` takes its notes from that section, through a small extract step
  (`tools/package/notes.sh <version>`). So the site and the release can't differ.
- `tools/package/README.md` says so.

**The page.** `publish.sh` builds `index.html` from `CHANGELOG.md`, with a small Node script
(`tools/package/site.mjs`; Node is already used by the tools, and no package is added). It
renders only that Markdown subset, and every character of the text is HTML-escaped. From
top to bottom:

1. **Header.** "ferrowall", then the latest version, its date, the OPNsense version it is
   verified against (from the notes' first sentence, or a field in the section heading:
   builder's choice), and a link to the GitHub repo.
2. **Update box.**
   - `pkg upgrade ferrowall`, with a copy button.
   - The line "Update OPNsense first, then ferrowall: a release is verified against one
     OPNsense release."
3. **The newest release, open in full.**
4. **Earlier releases**, each a closed `<details>`: version, date and summary, opening to
   its full notes.
5. **First install**, a closed `<details>`: the six commands, then `https://<box>:8443`.

**Look.**
- A system font stack, and a readable measure (about 70 characters).
- Light and dark from `prefers-color-scheme`.
- It works on a phone at 390 px.
- The copy button is the only script, and the page reads fully without it.

**Tests** (in `tools/package/test`, the way the other package scripts are tested):
- the renderer on each construct:
  - a bold line as a subheading;
  - a list item with a wrapped line;
  - inline code;
  - escaping of `<`, `&` and `"`;
- the page:
  - the newest release is open and the others are folded;
  - the update command and first-install block are present;
- `notes.sh` extracts exactly one section.

## Left to the builder

- Exact CSS.
- Whether the OPNsense version comes from the heading or the notes.
- How `site.mjs` is invoked from `publish.sh`.

Publishing the new page goes through Stephen's usual "publish" approval.
