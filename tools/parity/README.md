# Parity tool

This command checks ferrowall against the stock OPNsense GUI on a test system: every menu page
as a person sees it. Run it before every release, and before an area lands in the rebuild.

```
npm install
npm test                      # the comparison rules' own tests
```

It needs a running OPNsense with both GUIs reachable. On the lab VM (see `tools/guest`):
- the stock GUI is at `http://127.0.0.1:10440`, an SSH tunnel to the guest's port 8441;
- ferrowall is at `http://127.0.0.1:10443`.

Credentials come from the environment, never from the command line:
`PARITY_USER` and `PARITY_PASS` (on the lab VM, its test login). `PARITY_CHROME` can point at an
installed Chrome instead of Playwright's own browser.

## Screens

```
node bin/parity.mjs --php http://127.0.0.1:10440 --rust http://127.0.0.1:10443 --out out/run1
node bin/parity.mjs --php … --rust … --only /ui/cron --only /firewall_nat_out.php --out out/cron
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

The exit status is 0 only when every page and file matched.

`--self-check` is the negative control. It makes three changes a person would notice to every
matching ferrowall signature (a heading or label gone, a dropdown option gone, an extra box
ticked) and fails unless the comparison notices all of them.

## Masks

`src/masks.js` holds everything the comparison ignores or waits for, each with its reason:
- extra waits for slow pages;
- generated WireGuard keys;
- each GUI's own frame calls;
- placeholder options.

A new mask is only for a value that changes between two loads of the same stock page. A
difference that is not one of those is a bug to fix, never something to mask.

## Adding a page

Add its URL to `pages.json` in menu order, and run with `--only <url>` until it matches.
