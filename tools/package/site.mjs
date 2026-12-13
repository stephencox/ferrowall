// site.mjs <changelog>: the package site's index page, on stdout, built from CHANGELOG.md.
// The notes use a small subset of Markdown (paragraphs, bold-only subheadings, "- " lists
// nested by two spaces, inline code and bold); it is rendered here, escaped, with no autolinks.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const REPO = "https://github.com/stephencox/ferrowall";
const INSTALL = `mkdir -p /usr/local/etc/pkg/keys
fetch -o /usr/local/etc/pkg/keys/ferrowall.pub https://stephencox.github.io/ferrowall-pkg/ferrowall.pub
fetch -o /usr/local/etc/pkg/repos/ferrowall.conf https://stephencox.github.io/ferrowall-pkg/ferrowall.conf
pkg install ferrowall
sysrc -f /etc/rc.conf.d/ferrowall ferrowall_enable=YES
configctl ferrowall start`;

const escapeHtml = (text) =>
  text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");

function inline(text) {
  const codes = [];
  const held = escapeHtml(text).replace(/`([^`]+)`/g, (_, code) => {
    codes.push(`<code>${code}</code>`);
    return `\uE000${codes.length - 1}\uE000`;
  });
  return held
    .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
    .replace(/\uE000(\d+)\uE000/g, (_, n) => codes[Number(n)]);
}

const indentOf = (line) => line.length - line.trimStart().length;
const isItem = (line) => /^\s*- /.test(line);
const subheading = (line) => {
  const bold = /^\*\*([^*]+)\*\*$/.exec(line.trim());
  if (bold) return bold[1];
  const hash = /^## (?![0-9])(.+)$/.exec(line);
  return hash ? hash[1] : null;
};

// The list whose items sit at `indent`, from lines[i]: [html, next index].
function renderList(lines, i, indent) {
  let html = "<ul>";
  while (
    i < lines.length &&
    isItem(lines[i]) &&
    indentOf(lines[i]) === indent
  ) {
    let text = lines[i].trim().slice(2);
    let nested = "";
    i++;
    while (
      i < lines.length &&
      lines[i].trim() !== "" &&
      indentOf(lines[i]) > indent
    ) {
      if (isItem(lines[i]) && indentOf(lines[i]) === indent + 2) {
        let list;
        [list, i] = renderList(lines, i, indent + 2);
        nested += list;
      } else {
        text += ` ${lines[i].trim()}`;
        i++;
      }
    }
    html += `<li>${inline(text)}${nested}</li>`;
  }
  return [`${html}</ul>`, i];
}

export function renderMarkdown(text) {
  const lines = text.split("\n");
  const out = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (line.trim() === "") {
      i++;
    } else if (subheading(line) !== null) {
      out.push(`<h3>${inline(subheading(line))}</h3>`);
      i++;
    } else if (isItem(line)) {
      let list;
      [list, i] = renderList(lines, i, indentOf(line));
      out.push(list);
    } else {
      const para = [];
      while (
        i < lines.length &&
        lines[i].trim() !== "" &&
        !isItem(lines[i]) &&
        subheading(lines[i]) === null
      ) {
        para.push(lines[i].trim());
        i++;
      }
      out.push(`<p>${inline(para.join(" "))}</p>`);
    }
  }
  return out.join("\n");
}

export function parseChangelog(text) {
  const releases = [];
  let current = null;
  for (const line of text.split("\n")) {
    const heading = /^## ([0-9][^ ]*) \(([^)]*)\)\s*$/.exec(line);
    if (heading) {
      current = { version: heading[1], date: heading[2], lines: [] };
      releases.push(current);
    } else if (/^## [0-9]/.test(line)) {
      throw new Error(`malformed release heading: ${line}`);
    } else if (current) {
      current.lines.push(line);
    }
  }
  return releases.map(({ version, date, lines }) => {
    while (lines.length && lines[0].trim() === "") lines.shift();
    let summary = "";
    const found = /^_(.*)_$/.exec(lines[0] ?? "");
    if (found) {
      summary = found[1];
      lines.shift();
    }
    return { version, date, summary, body: lines.join("\n").trim() };
  });
}

const STYLE = `
:root { --fg: #1c1c1e; --bg: #fff; --muted: #596066; --rule: #d4d8dc; --code: #eef0f2; --link: #0a5ec2; }
@media (prefers-color-scheme: dark) {
  :root { --fg: #e6e8ea; --bg: #16181a; --muted: #9aa3ab; --rule: #33383d; --code: #23272b; --link: #6cb0ff; }
}
body { font: 16px/1.5 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif; color: var(--fg); background: var(--bg); max-width: 70ch; margin: 0 auto; padding: 1rem; }
a { color: var(--link); }
h1 { margin-bottom: 0.25rem; }
h2 { margin-top: 2rem; border-bottom: 1px solid var(--rule); padding-bottom: 0.25rem; }
h3 { margin-bottom: 0.25rem; }
.meta { color: var(--muted); margin: 0.25rem 0; }
pre, code { font-family: ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace; background: var(--code); border-radius: 4px; }
code { padding: 0.1em 0.3em; font-size: 0.9em; overflow-wrap: anywhere; }
pre { padding: 0.75rem; overflow-x: auto; }
pre code { padding: 0; background: none; overflow-wrap: normal; }
.box { border: 1px solid var(--rule); border-radius: 6px; padding: 0.25rem 1rem 0.75rem; margin: 1.5rem 0; }
.box button { font: inherit; padding: 0.25rem 0.75rem; }
details { border: 1px solid var(--rule); border-radius: 6px; padding: 0.5rem 1rem; margin: 0.75rem 0; }
summary { cursor: pointer; font-weight: 600; display: list-item; }
summary .sum { font-weight: 400; color: var(--muted); }
`;

const SCRIPT = `
const pre = document.getElementById("update");
const button = document.createElement("button");
button.type = "button";
button.textContent = "Copy";
button.addEventListener("click", async () => {
  await navigator.clipboard.writeText(pre.textContent);
  button.textContent = "Copied";
  setTimeout(() => { button.textContent = "Copy"; }, 2000);
});
pre.after(button);
`;

function renderRelease(release, level) {
  const body = release.body ? renderMarkdown(release.body) : "";
  const summary = release.summary
    ? `<p><em>${inline(release.summary)}</em></p>`
    : "";
  return `<h${level}>${escapeHtml(release.version)} (${escapeHtml(release.date)})</h${level}>\n${summary}\n${body}`;
}

function renderEarlier(release) {
  const sum = release.summary
    ? ` <span class="sum">${inline(release.summary)}</span>`
    : "";
  const body = release.body ? `\n${renderMarkdown(release.body)}` : "";
  return `<details>
<summary>${escapeHtml(release.version)} (${escapeHtml(release.date)})${sum}</summary>${body}
</details>`;
}

export function renderPage(releases) {
  const [latest, ...earlier] = releases;
  const opnsense = latest
    ? /verified against OPNsense ([0-9][0-9A-Za-z._]*[0-9A-Za-z])/.exec(
        latest.body,
      )?.[1]
    : undefined;
  const meta = latest
    ? `<p class="meta">Latest: ${escapeHtml(latest.version)} (${escapeHtml(latest.date)})${
        opnsense
          ? ` <span>verified against OPNsense ${escapeHtml(opnsense)}</span>`
          : ""
      }</p>`
    : "";
  const newest = latest
    ? `<section>\n${renderRelease(latest, 2)}\n</section>`
    : "";
  const older = earlier.length
    ? `<section>\n<h2>Earlier releases</h2>\n${earlier.map(renderEarlier).join("\n")}\n</section>`
    : "";
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ferrowall packages</title>
<style>${STYLE}</style>
</head>
<body>
<header>
<h1>ferrowall packages</h1>
${meta}
<p class="meta"><a href="${REPO}">ferrowall on GitHub</a></p>
</header>
<section class="box">
<h2>Update</h2>
<pre id="update">pkg upgrade ferrowall</pre>
<p>Update OPNsense first, then ferrowall: a release is verified against one OPNsense release.</p>
</section>
${newest}
${older}
<details>
<summary>First install</summary>
<p>The signed FreeBSD package repository for <a href="${REPO}">ferrowall</a>, a web GUI for OPNsense. On the OPNsense box, as root:</p>
<pre>${escapeHtml(INSTALL)}</pre>
<p>Then open <code>https://&lt;box&gt;:8443</code>. The stock GUI is untouched.</p>
</details>
<script>${SCRIPT}</script>
</body>
</html>
`;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  if (process.argv.length !== 3) {
    console.error("usage: node site.mjs <changelog>");
    process.exit(2);
  }
  const file = process.argv[2];
  let text;
  try {
    text = readFileSync(file, "utf8");
  } catch {
    console.error(`site: cannot read ${file}`);
    process.exit(2);
  }
  let releases;
  try {
    releases = parseChangelog(text);
  } catch (error) {
    console.error(`site: ${file}: ${error.message}`);
    process.exit(2);
  }
  if (releases.length === 0) {
    console.error(`site: no releases in ${file}`);
    process.exit(2);
  }
  process.stdout.write(renderPage(releases));
}
