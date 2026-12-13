import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseChangelog, renderMarkdown, renderPage } from "../site.mjs";

const FIXTURE = `What changed.

## 0.3.0 (2026-12-12)

_Third._

Body three, verified against OPNsense 26.7.11, as before.

## 0.2.0 (2026-12-11)

_Second._

Body two.

## 0.1.0 (2026-12-10)

_First._

Body one.

## Install

Steps.
`;

const INSTALL = [
  "mkdir -p /usr/local/etc/pkg/keys",
  "fetch -o /usr/local/etc/pkg/keys/ferrowall.pub https://stephencox.github.io/ferrowall-pkg/ferrowall.pub",
  "fetch -o /usr/local/etc/pkg/repos/ferrowall.conf https://stephencox.github.io/ferrowall-pkg/ferrowall.conf",
  "pkg install ferrowall",
  "sysrc -f /etc/rc.conf.d/ferrowall ferrowall_enable=YES",
  "configctl ferrowall start",
];

test("a bold line is a subheading", () => {
  assert.match(renderMarkdown("**On a phone**"), /<h3>On a phone<\/h3>/);
});

test("a ## line inside a body is a subheading", () => {
  assert.match(renderMarkdown("## Install"), /<h3>Install<\/h3>/);
});

test("a wrapped line is part of its item", () => {
  const html = renderMarkdown("- one\n  two - three\n- four");
  assert.equal(html.match(/<li>/g).length, 2);
  assert.match(html, /<li>one two - three<\/li>/);
});

test("a nested item is its own list", () => {
  const html = renderMarkdown(
    "- Pages: 237 of 245 match.\n  - The other 8 are known.\n    - `/a` differed once.\n  - Second.\n- Last.",
  );
  assert.equal(html.match(/<ul>/g).length, 3);
  assert.match(
    html,
    /<li>Pages: 237 of 245 match\.<ul><li>The other 8 are known\.<ul><li><code>\/a<\/code> differed once\.<\/li><\/ul><\/li><li>Second\.<\/li><\/ul><\/li><li>Last\.<\/li>/,
  );
});

test("paragraph lines are joined with a space", () => {
  assert.match(
    renderMarkdown("one\ntwo\n\nthree"),
    /<p>one two<\/p>\s*<p>three<\/p>/,
  );
});

test("inline code and bold", () => {
  const html = renderMarkdown("use `pkg` and **this**");
  assert.match(html, /<code>pkg<\/code>/);
  assert.match(html, /<strong>this<\/strong>/);
});

test("escapes every character", () => {
  const html = renderMarkdown('**`a<b & "c"`**');
  assert.match(html, /&lt;/);
  assert.match(html, /&amp;/);
  assert.match(html, /&quot;/);
  assert.doesNotMatch(html, /<b/);
});

test("a bare URL stays plain text", () => {
  const html = renderMarkdown(
    "See https://stephencox.github.io/ferrowall-pkg/ now.",
  );
  assert.doesNotMatch(html, /<a /);
  assert.match(html, /https:\/\/stephencox\.github\.io\/ferrowall-pkg\//);
});

test("parse", () => {
  const releases = parseChangelog(FIXTURE);
  assert.deepEqual(
    releases.map((r) => [r.version, r.date, r.summary]),
    [
      ["0.3.0", "2026-12-12", "Third."],
      ["0.2.0", "2026-12-11", "Second."],
      ["0.1.0", "2026-12-10", "First."],
    ],
  );
  assert.equal(
    releases[0].body,
    "Body three, verified against OPNsense 26.7.11, as before.",
  );
  assert.equal(releases[1].body, "Body two.");
  assert.equal(releases[2].body, "Body one.\n\n## Install\n\nSteps.");
});

test("the newest is open, the rest fold", () => {
  const html = renderPage(parseChangelog(FIXTURE));
  const open = html.slice(0, html.indexOf("Earlier releases"));
  assert.match(open, /<h2>0\.3\.0 \(2026-12-12\)<\/h2>/);
  assert.match(open, /Body three/);
  assert.doesNotMatch(
    open.replace(/<details[\s\S]*?<\/details>/g, ""),
    /Body two/,
  );
  const folds = html.match(/<details[\s\S]*?<\/details>/g);
  assert.equal(folds.length, 3);
  assert.match(folds[0], /<summary>[\s\S]*0\.2\.0[\s\S]*Second\./);
  assert.match(folds[1], /<summary>[\s\S]*0\.1\.0[\s\S]*First\./);
  assert.doesNotMatch(
    html.replace(/<details[\s\S]*?<\/details>/g, ""),
    /0\.2\.0/,
  );
});

test("the header has the latest version, date and OPNsense", () => {
  const html = renderPage(parseChangelog(FIXTURE));
  assert.match(html, /<h1>ferrowall packages<\/h1>/);
  assert.match(html, /0\.3\.0[\s\S]*2026-12-12[\s\S]*OPNsense 26\.7\.11/);
  assert.doesNotMatch(
    html.slice(0, html.indexOf("</header>")),
    /OPNsense 26\.7\.11,/,
  );
});

test("no OPNsense version in the newest body leaves it out", () => {
  const html = renderPage(
    parseChangelog("## 1.0.0 (2027-01-01)\n\n_One._\n\nNothing."),
  );
  assert.doesNotMatch(
    html.slice(0, html.indexOf("</header>")),
    /verified against/,
  );
});

test("one release", () => {
  const html = renderPage(
    parseChangelog("## 1.0.0 (2027-01-01)\n\n_One._\n\nBody."),
  );
  assert.doesNotMatch(html, /Earlier releases/);
});

test("a summary-only release", () => {
  const html = renderPage(
    parseChangelog(
      "## 0.2.0 (2026-12-11)\n\n_Two._\n\nBody.\n\n## 0.1.0 (2026-12-10)\n\n_Only a summary._\n",
    ),
  );
  const fold = html.match(/<details>[\s\S]*?<\/details>/)[0];
  assert.match(fold, /<summary>[\s\S]*0\.1\.0[\s\S]*Only a summary\./);
  assert.doesNotMatch(fold, /<ul>|<p>/);
});

test("update and install", () => {
  const html = renderPage(parseChangelog(FIXTURE));
  assert.match(html, /pkg upgrade ferrowall/);
  assert.match(
    html,
    /Update OPNsense first, then ferrowall: a release is verified against one OPNsense release\./,
  );
  const folds = html.match(/<details[\s\S]*?<\/details>/g);
  const install = folds.find((d) => d.includes("pkg install ferrowall"));
  for (const command of INSTALL) assert.ok(install.includes(command), command);
  assert.match(install, /<code>https:\/\/&lt;box&gt;:8443<\/code>/);
  assert.match(install, /The stock GUI is untouched\./);
});

test("the page needs nothing from elsewhere", () => {
  const html = renderPage(parseChangelog(FIXTURE));
  assert.doesNotMatch(html, /<link|src=|@import/);
  const rest = html
    .replaceAll("https://github.com/stephencox/ferrowall", "")
    .replaceAll("https://stephencox.github.io/ferrowall-pkg/", "")
    .replaceAll("https://&lt;box&gt;:8443", "");
  assert.doesNotMatch(rest, /http/);
  const hrefs = [...html.matchAll(/<a href="([^"]*)"/g)].map((m) => m[1]);
  assert.equal(hrefs.length, html.match(/<a /g).length);
  assert.deepEqual(
    [...new Set(hrefs)],
    ["https://github.com/stephencox/ferrowall"],
  );
  assert.match(html, /<html lang="en">/);
  assert.match(html, /<title>ferrowall packages<\/title>/);
  assert.equal(html.match(/<script/g).length, 1);
});

test("the real changelog renders", () => {
  const text = readFileSync(
    new URL("../../../CHANGELOG.md", import.meta.url),
    "utf8",
  );
  const releases = parseChangelog(text);
  const headings = text.split("\n").filter((l) => /^## [0-9]/.test(l));
  assert.equal(releases.length, headings.length);
  assert.ok(headings.length >= 7);
  const html = renderPage(releases);
  const first = releases[0].version;
  const outside = html.replace(/<details[\s\S]*?<\/details>/g, "");
  assert.match(outside, new RegExp(`<h2>${first.replaceAll(".", "\\.")} \\(`));
  assert.equal(html.match(/<details/g).length, headings.length);
  const opnsense =
    /verified against OPNsense ([0-9][0-9A-Za-z._]*[0-9A-Za-z])/.exec(
      releases[0].body,
    )[1];
  assert.match(
    html,
    new RegExp(`OPNsense ${opnsense.replaceAll(".", "\\.")}<`),
  );
  assert.doesNotMatch(html, /<a href="https:\/\/stephencox\.github\.io/);
});

test("the newest release's summary is italic", () => {
  const html = renderPage(parseChangelog(FIXTURE));
  assert.match(html, /<p><em>Third\.<\/em><\/p>/);
  assert.doesNotMatch(html, /<em>Second\./);
});

test("a malformed release heading throws", () => {
  assert.throws(
    () =>
      parseChangelog(
        "## 0.5.0 (2027-01-01\n\nBody.\n\n## 0.4.0 (2026-12-13)\n\nOld.\n",
      ),
    /0\.5\.0 \(2027-01-01/,
  );
});

const SITE = fileURLToPath(new URL("../site.mjs", import.meta.url));
function cli(content) {
  const file = join(mkdtempSync(join(tmpdir(), "site-")), "CHANGELOG.md");
  if (content !== null) writeFileSync(file, content);
  return spawnSync("node", [SITE, file], { encoding: "utf8" });
}

test("the CLI exits 2 for a malformed heading", () => {
  const run = cli("## 0.5.0 (2027-01-01\n\nBody.\n");
  assert.equal(run.status, 2);
  assert.equal(run.stdout, "");
  assert.match(run.stderr, /^site: /);
});

test("the CLI exits 2 when no release parses", () => {
  for (const text of ["", "Just text.\n"]) {
    const run = cli(text);
    assert.equal(run.status, 2);
    assert.equal(run.stdout, "");
    assert.match(run.stderr, /no releases/);
  }
});

test("the CLI exits 2 for an unreadable changelog", () => {
  const run = cli(null);
  assert.equal(run.status, 2);
  assert.match(run.stderr, /^site: cannot read .*CHANGELOG\.md\n$/);
});

test("the CLI renders a good changelog", () => {
  const run = cli(FIXTURE);
  assert.equal(run.status, 0);
  assert.match(run.stdout, /^<!doctype html>/);
});
