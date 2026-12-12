# Parity tool

These two commands check ferrowall against the stock OPNsense GUI on a test system: every menu
page as a person sees it, and the answers of the API calls the pages make. Run them before every
release, and before an area lands in the rebuild.

```
npm install
npm test                      # the comparison rules' own tests
(cd ../.. && npx biome check) # lint and format, as CI runs it
```

They need a running OPNsense with both GUIs reachable. On the lab VM (see `tools/guest`):
- the stock GUI is at `http://127.0.0.1:10440`, an SSH tunnel to the guest's port 8441;
- ferrowall is at `http://127.0.0.1:10443`;
- SSH is on port 10022.

Credentials come from the environment, never from the command line:
`PARITY_USER` and `PARITY_PASS` (on the lab VM, its test login). `PARITY_CHROME` can point at an
installed Chrome instead of Playwright's own browser.

On a real box (both GUIs over HTTPS with the box's self-signed certificate) set
`PARITY_INSECURE=1` to accept it, and compare only what reads: `sets/live-reads.json` (404 GETs
from the other sets, without anything that acts, reaches out, exports or names a secret) with
`api.mjs`, and `parity.mjs --except /ui/core/firmware#checkupdate` (it runs a firmware check).
Never run a set that POSTs against a box that isn't a test VM.

## Screens

```
node bin/parity.mjs --php http://127.0.0.1:10440 --rust http://127.0.0.1:10443 --out out/run1
node bin/parity.mjs --php … --rust … --only /ui/cron --only /firewall_scrub.php --out out/cron
node bin/parity.mjs --self-check out/run1/sigs.jsonl
```

Each of the pages in `pages.json` (the 26.7 menu, its tabs and the stock GUI's own links) is
opened in both GUIs. Its signature (`src/signature.js`) records:
- the headings, tabs, table headers, labels and buttons;
- the dropdowns, with their options and selection;
- the values in the fields, and the ticked boxes with their labels;
- grid rows switched on and off;
- the API calls the page made.

Everything the stock page shows must appear in ferrowall's page. ferrowall may show more.
A stock page with none of those fields (the license, a status summary) is compared by its text
instead, ignoring spacing and numbers, so a page left blank in ferrowall cannot match it.

`report.txt` starts with:

```
pages: N ok: N diff: N not captured: N | server-rendered PHP pages where the SPA reads over the API: N
files: N ok: N
```

- **diff** pages are listed below the summary with the reasons.
- **not captured** means a side did not load or sign in, and counts as a failure.
- **server-rendered** pages are legacy `.php` pages, where the stock GUI renders data on the
  server and ferrowall reads the same data over the API. Their API calls are compared only for
  the calls the stock page makes too.
- **files** (`files.json`) are fetched from both GUIs and must be byte-identical.

The exit status is 0 only when every page and file matched. `--only` with a URL that is not in
`pages.json` is refused.

The run is not entirely read-only: `/ui/core/firmware#checkupdate` asks the guest to check for
updates, as opening that tab does.

`--self-check` is the negative control. It makes four changes a person would notice to every
matching ferrowall signature (a heading or label gone, a dropdown option gone, an extra box
ticked, the page left blank) and fails unless the comparison notices all of them.

## Menu

```
PARITY_USER=… PARITY_PASS=… node bin/menu.mjs --php http://127.0.0.1:10440 --rust http://127.0.0.1:10443
```

Signs in to both GUIs as the same user and reads the sidebar each draws: every section and link,
by its path of names and its URL, in order. It reports what is missing, extra, renamed, at a
different URL or in a different order, and exits 0 only when the two menus are the same. Run it as
root, as a user with few privileges (the ACL trims both menus) and as a user whose own language is
not English.

## API

```
node bin/api.mjs --set sets/searches.json --out out/searches
node bin/api.mjs --set sets/firewall-saves.json --out out/saves --verify-config verified-config.xml
node bin/api.mjs --set sets/noop-saves.json --side php --out out/noop-php --verify-config verified-config.xml
node bin/api.mjs --set sets/foundation.json --api-key-file <file> --out out/foundation --verify-config verified-config.xml
```

Both GUIs are signed in through their login form, as a person would, and each call goes with
that browser session and its CSRF token, so both are asked as the same kind of client. A call in
a set is `[method, path, body, options]`: `{"client": "anonymous"}` sends it without a session,
and `{"client": "apikey"}` with the API key in `--api-key-file` (`key:secret`). Both GUIs read the
same `config.xml`, so one key serves both. Both sides' answers are unescaped before they are
compared, since both escape HTML for a session client.

Each call in a set is sent to both GUIs and the answers compared as a client sees them:
- the HTTP status;
- keys and their order;
- values (a number equals its string, as PHP mixes them);
- lists versus objects.

Every set with a POST that is not a search may save config (`reads` holds a subnet meant to fail
validation; `firewall-saves`, `nat-validation` and `noop-saves` save). `bin/api.mjs` refuses to
run such a set without `--verify-config <file>`, a copy of `/conf/config.xml` taken before, and
the run fails unless the guest's config is unchanged apart from the revision and
`persisted_at` stamps.
`--side php` or `--side rust` sends a set to one GUI only, so `config.xml` can be read between
the two.

## Masks

`src/masks.js` holds everything the comparison ignores or waits for, each with its reason:
- extra waits for slow pages;
- generated WireGuard keys;
- each GUI's own frame calls;
- placeholder options;
- a grid's paging line, which each GUI's grid draws its own way;
- the API answers that differ between two reads of the stock API itself, such as counters,
  process lists and fresh DUIDs. A live list is still compared by the shape of its entries, and
an empty list never matches a full one. A map keyed by live data (`maps`: Unbound's top
domains) is compared by its values' shape, its keys free.

A new mask is only for a value that changes between two loads of the same stock page, or for
page furniture that is compared another way. A difference that is not one of those is a bug to
fix, never something to mask.

## Adding a page

Add its URL to `pages.json` in menu order, and run with `--only <url>` until it matches.

## Phones and screenshots

`bin/phone.mjs` checks ferrowall alone at 390×844:

    PARITY_USER=… PARITY_PASS=… node bin/phone.mjs --rust <url> [--only <url> ... | --except <url> ...]

A page fails when it scrolls sideways, draws a grid (`[data-grid]`) as a table, shows rows
without cards, or has an Edit dialog on a phone (opened from a card's Actions menu) that lacks a
field the desktop dialog (1440×1000) has. One line per failing page, then `phone: ok` or
`phone: FAILED (<n> pages)`; exit status 1 on failure.

`bin/shots.mjs --rust <url> --out <dir> [--only <url> ...]` writes a PNG per page at 1440×1000
and 390×844, light and dark, named `<slug>-<width>-<scheme>.png`.

## Timing

`bin/timing.mjs` times every page of `pages.json` that ferrowall draws, at 1440×1000, moving
inside the app as a menu link does (it only navigates and waits, and never clicks a control):

    PARITY_USER=… PARITY_PASS=… node bin/timing.mjs --rust <url> --out <file.json> [--only <url> ... | --except <url> ...]

Per page it measures the layout (until `main[data-path]` names the page, path and query), the
data (until no `/api/` or `/ferrowall/` request, streams apart, has been in flight for 500 ms
and no loading spinner shows; capped at 15 s) and, for a page with a grid, the revisit (away to
the next page and back, until the first `[data-grid]` inside that `main` has a data row or card
again). The layout and the revisit are timed inside the page, as the user sees them: before each
move a probe (`navigateAndStamp` in `src/timing.js`) stamps `performance.now()` at the
`pushState`, and a MutationObserver, with one more check at the next animation frame, stamps
when the marker and the grid's first row first exist. The script reads the stamps back, waiting
at most 15 s, so Playwright's polling and its round trips are not counted. The data is timed
from the script, from the move until the network is quiet. A page ferrowall doesn't draw shows its
"This page opens in the PHP GUI." placeholder (`[data-php-gui]`); it gets no sample and is
counted in `skipped (PHP GUI)`, printed after the summary. A page that never shows its marker
(a redirect, a timeout) keeps a sample of nulls. `--out` gets every sample, the skipped count
and the medians and 95th percentiles (nearest rank); the console gets one summary line, a line
per sample over the targets (layout 200 ms, revisit 100 ms), then the skipped count. Exit status
is 0: it measures, and the numbers are judged by whoever reads them.
