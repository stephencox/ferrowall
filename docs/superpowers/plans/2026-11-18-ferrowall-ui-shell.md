# ferrowall UI Shell Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A React UI that ferrowall serves at OPNsense's own page URLs. It has:
- the menu, the menu search and the sign-out, as the signed-in user may see them;
- settings forms and grids built from the installed form XML, talking to the stock API;
- the PHP GUI's language;
- every page it doesn't render yet, plugin pages included, opening in the PHP GUI.

The area plans then add pages to it without touching the shell.

**Architecture:**
- **Translation is the server's, as in PHP.**
  - `gettext()` becomes a `Catalog` read from OPNsense's own `.mo` files.
  - It is applied at every place the ported PHP calls `gettext`: menu names, form labels,
    help and hints, grid columns, and model validation messages and option labels.
  - The language is `ControllerRoot::setLang()`'s: `system/language`, overridden by the user's
    own `language`.
- **A few endpoints of ferrowall's own, under `/ferrowall/`.** They have no PHP twin:
  - the shell's facts (user, hostname, language, where the PHP GUI listens);
  - the catalog for the UI's own strings;
  - forms and form grids.
  They need a signed-in session but no page privilege, because they serve OPNsense's
  installed definitions, not data.
- **The UI follows OPNsense's file layout.**
  - A Volt view `views/OPNsense/<Module>/<name>.volt` gets its twin at
    `ui/src/views/<module>/<name>.tsx`.
  - A legacy page `www/<page>.php` gets its twin at `ui/src/www/<page>.tsx`.
  - The generic pieces are twins of the stock JS helpers they replace: `mapDataToFormUI`,
    `saveFormToEndpoint`, `UIBootgrid`.
- **Routing.** The browser's real path is the page. The server already serves `index.html`
  for `/ui/...` and `*.php`.
  - One registry maps a path to its page component.
  - A path that isn't registered opens in the PHP GUI.
  - A `#fragment` is the page's tab, as in the stock GUI.

**Tech Stack:**
- **Server:** Rust as before (Rust 1.100, edition 2021, `cargo --offline`). The `.mo` reader
  is written here. `gettext-rs` wraps C, so it's out.
- **UI:** Node 26 and TypeScript, with every version pinned exactly and `package-lock.json`
  committed.
  - react and react-dom 19.3.1;
  - @mui/material and @mui/icons-material 9.5.0, @emotion/react 11.14.0, @emotion/styled
    11.14.1;
  - dev: vite 8.3.8, @vitejs/plugin-react 6.3.0, typescript 6.0.3, eslint 10.8.0,
    @eslint/js 10.0.1, typescript-eslint 8.71.0, eslint-plugin-react-hooks 7.1.1,
    globals 17.13.0;
  - dev: prettier 3.10.1 (the parity tool's), vitest 5.1.0, jsdom 31.0.1,
    @testing-library/react 16.3.3, @testing-library/user-event 14.6.8,
    @testing-library/jest-dom 7.0.1, @types/react and @types/react-dom 19.3.0.
- **Packages.** All of these are in the local npm cache. Install with `npm install --offline`.
  If a dependency of theirs is missing, stop and ask before any download (Global Constraints).
- **No router or data-fetching library.** The registry and one fetch wrapper are smaller than
  either.
- **MUI** follows the web stack rule (Rust backend, React and MUI).

**Spec:** `docs/superpowers/specs/2026-11-16-upstream-submission-design.md`. Roadmap item 4 of
`docs/superpowers/plans/2026-11-16-ferrowall-groundwork.md`.

## Global Constraints

- Everything in the Groundwork, Model core and Server foundation plans' Global Constraints
  applies:
  - no `unsafe`, no `#[allow]`, no lint-disable comments;
  - the names, the commit author and trailer, pushes as `stephencox`;
  - the reference VM is not written to;
  - golden files are recorded only on the throwaway VM, through `record.sh`'s `no_keys` guard.
- **No downloads without asking.** That covers both `cargo` and `npm`, which run offline.
- **ESLint and prettier at their defaults** (spec, Readability). ESLint uses the
  recommended sets of `@eslint/js`, `typescript-eslint` (type-checked) and `react-hooks`.
  `eslint-disable` comments and `// @ts-ignore` are not used.
- **TypeScript runs `strict`.** `any` is not used. The API's JSON is typed by the interfaces
  each task names.
- **Never made-up data (spec, anti-goal).**
  - A page the UI doesn't have says so and links to the PHP GUI.
  - A failed call shows the error.
  - Recorded PHP answers are used only in tests, read from `crates/ferrowall-api/testdata/`.
- **Never run text as HTML.**
  - The UI never uses `dangerouslySetInnerHTML`.
  - Form help, which OPNsense writes with markup, goes through the one sanitizer Task 5
    defines.
- **The PHP is the authority.** Each task names the PHP and JS it matches. The stock JS is on
  the throwaway VM under `/usr/local/opnsense/www/js/`: read `opnsense.js`, `opnsense_ui.js`
  and `opnsense_bootgrid_plugin.js`, or whatever 26.7 names its grid wrapper.
- **Stephen reads Task 1 before it lands.** It changes `ferrowall-model`. Per his standing
  instruction, this goes on the read-later list, not a stop.

## Review Focus

1. **A session that expires while a page is open.** The next call takes the person to the
   login page and, once they sign in, back to the same page. It never leaves a blank page or
   raw JSON. Pinned in Task 3: `a_signed_out_answer_goes_to_the_login_page_and_back`.
2. **Text holding `&`, `<` or quotes.** The API escapes HTML for session clients. Such text
   shows and saves exactly as typed: never double-escaped, never run as HTML. Form help keeps
   its links and bold, and nothing else. Pinned in:
   - Task 5: `an_escaped_value_shows_and_saves_as_typed`,
     `help_markup_keeps_links_and_drops_scripts`;
   - Task 6: `a_description_with_an_ampersand_shows_as_typed`.
3. **A validation error on a field the person can't see**: an advanced field hidden, or
   another tab. The tab is opened and the advanced fields revealed, so the message is seen.
   Pinned in Task 5: `a_validation_error_on_a_hidden_field_is_shown`.
4. **Menu URLs that aren't plain pages:**
   - a fragment (`/ui/core/firmware#status`);
   - the sign-out (`/index.php?logout`);
   - a plugin's page, or a core page not ported yet.
   Each opens where it belongs. Pinned in Task 4: `menu_urls_open_where_they_belong`.
5. **A user's language that is a path, or names a catalog that isn't installed.** The
   answer is English. No file outside the locale directory is read, and no request fails.
   Pinned in Task 1: `a_language_outside_its_alphabet_is_english`,
   `a_missing_catalog_is_english`.

---

### Task 1: gettext and the language, on the server

**Files:**
- Create: `crates/ferrowall-model/src/gettext.rs` (PHP's `gettext()` over a GNU `.mo` file)
- Modify: the `ferrowall-model` files whose PHP twins call `gettext`.
  - These include `BaseField.php` ("A value is required.", "Validation failed."),
    `BooleanField`, `CSVListField`, `MacAddressField`, `UrlField`, `ArrayField`,
    `AutoNumberField`, `JsonKeyValueStoreField` and `CallbackValidator`.
  - Find the full list with
    `grep -rln gettext /usr/local/opnsense/mvc/app/models/OPNsense/Base` on the throwaway.
  - Only files with a Rust twin are in scope.
- Modify: `crates/ferrowall-api/src/menu/menu_item.rs` (`MenuItem` names, translated on set),
  `src/forms.rs` (`getForm`, `getFormGrid`), `src/base/controller_root.rs` (`setLang`),
  `src/lib.rs` (`AppState::catalog`, `Call::catalog`, the `--locale-dir` flag)
- Create: `tools/goldens/gettext.php` and `crates/ferrowall-api/testdata/goldens/gettext.php.json`
- Create: `crates/ferrowall-api/testdata/locale/de_DE/LC_MESSAGES/OPNsense.mo`, copied from the
  throwaway (OPNsense core's own file, BSD-2)
- Extend: `tools/goldens/http_setup.php`. It adds a user `deutsch` with `<language>de_DE</language>`
  and the limited user's privileges plus `page-system-settings-cron`. Then extend
  `testdata/http/cases.json` with the `deutsch` client: `core/menu/tree`, `cron` add invalid,
  and `cron` search.
- Test: `crates/ferrowall-model/tests/gettext.rs`, `crates/ferrowall-api/tests/language.rs`,
  and the existing menu, forms and http replay tests

**Interfaces:**
- Produces:
  - `ferrowall_model::gettext::Catalog`, with these methods:
    - `Catalog::load(path: &Path) -> Result<Catalog, Error>`: both byte orders, UTF-8;
    - `Catalog::english() -> Catalog`;
    - `fn gettext<'a>(&'a self, msgid: &'a str) -> &'a str`;
    - `fn entries(&self) -> impl Iterator<Item = (&str, &str)>`.
    - A plural entry keys on its singular msgid and keeps form 0. The header entry (empty
      msgid) is not an entry.
  - The `ferrowall-model` entry points that produce user-visible text take `&Catalog`. The
    first argument after the model is the convention.
    - A message is translated before any `sprintf`-style substitution, as PHP orders them.
    - No global or thread-local state.
  - `controller_root::language(doc: &Document, username: Option<&str>) -> String`:
    - the default is `en_US`;
    - `system/language` when not empty;
    - then the named user's `language` when not empty.
  - `AppState::catalog(&self, language: &str) -> Arc<Catalog>`:
    - reads `<locale_dir>/<language>/LC_MESSAGES/OPNsense.mo` once per language;
    - `locale_dir` defaults to `/usr/local/share/locale`;
    - a language outside `[A-Za-z_]{2,16}`, or a missing or unreadable file, gives
      `Catalog::english()` with one syslog warning per language.
  - `Call` gains `pub catalog: Arc<Catalog>`: the session user's language, or for an API key
    the system language (`setLang` without a session).

- [ ] **Step 1: Record on the throwaway.**
  - `gettext.php` sets `de_DE.UTF-8` as `setLang()` does. It records `gettext()` for:
    - every menu `VisibleName`;
    - every label, help, hint and tab description in `controllers/*/*/forms/*.xml`;
    - every model validation message in the 26.7 tree.
  - Run `http.sh` for the new `deutsch` cases.
  - Copy `de_DE/LC_MESSAGES/OPNsense.mo` into testdata.
- [ ] **Step 2: Write the failing tests.**
  - In `ferrowall-model`: `every_recorded_msgid_translates_like_php` and
    `both_byte_orders_load`. The second builds a big-endian copy of the test catalog in the
    test.
  - Also in `ferrowall-model`: `an_untranslated_msgid_is_itself` and
    `validation_messages_are_translated_before_substitution`.
  - In `ferrowall-api`: `the_users_language_overrides_the_systems`,
    `an_api_key_call_uses_the_system_language`, `a_language_outside_its_alphabet_is_english`
    (`../../../etc/x`, `de_DE/../x`, an empty value), `a_missing_catalog_is_english`,
    `the_menu_tree_matches_php_in_german`, `forms_match_php_in_german`, and
    `cron_validation_messages_match_php_in_german`.
- [ ] **Step 3: Run them.** Expected: fail.
- [ ] **Step 4: Implement.** The `.mo` reader checks every offset and length against the file
  size and refuses a file that lies, as `Error::Malformed`.
- [ ] **Step 5: Run `cargo test --offline --workspace`, clippy and fmt.** Expected: all pass,
  including every existing English golden unchanged, and clean.
- [ ] **Step 6: Commit.** Message: "gettext: OPNsense's catalogs and setLang()'s language, for
  menus, forms and model messages, checked against PHP in German".

### Task 2: The shell's own endpoints

**Files:**
- Create: `crates/ferrowall-api/src/shell.rs`. These are ferrowall's own endpoints, with no
  PHP twin; the module comment says so.
- Modify: `src/base/controller_root.rs`. Split `do_auth` into
  `signed_in(state, doc, session, uri, remote) -> Result<(), Refusal>` (the session and expiry
  half, renewing `last_access`) and the ACL half. `do_auth` calls both, unchanged in effect.
- Modify: `src/lib.rs`. `/ferrowall/` is dispatched before the static files.
- Test: `crates/ferrowall-api/tests/http/shell.rs`

**Interfaces:**
- Consumes: Task 1's `language`, `AppState::catalog`, and Plan 3's `forms::form` and
  `forms::form_grid`.
- Produces. Every answer is JSON, not HTML-escaped. These are ferrowall's own endpoints, and
  the UI shows text as text and form help only through Task 5's `Markup`. Without a signed-in, unexpired session the answer is 401 with
  `{"status":401,"message":"Authentication Failed"}`.
  - `GET /ferrowall/shell` gives
    `{"user":String,"hostname":String,"language":String,"php_gui":{"protocol":"http"|"https","port":String}}`:
    - `hostname` is `system/hostname` + `.` + `system/domain`;
    - `php_gui` comes from `system/webgui/protocol` and `system/webgui/port`. An empty port is
      the protocol's default, 443 or 80.
  - `GET /ferrowall/translations` gives the user's catalog as one object, msgid → msgstr
    (`{}` for English).
  - `GET /ferrowall/forms/<Vendor>/<Module>/<name>` gives `forms::form`, translated.
  - `GET /ferrowall/forms/<Vendor>/<Module>/<name>/grid/<id>` gives `forms::form_grid`.
  - Each path segment must match `[A-Za-z0-9_]+`, or the answer is 404 `Endpoint not found`.
    A form that doesn't exist is also 404.
  - Every `/ferrowall/` answer carries `Cache-Control: no-store`.

- [ ] **Step 1: Write the failing tests:**
  - `the_shell_endpoints_need_a_signed_in_session`;
  - `an_expired_session_is_refused_and_cleared`;
  - `a_limited_user_may_read_forms_of_pages_they_cannot_open`. It documents the choice: the
    definitions are the installed package's, and the data stays behind the ACL;
  - `the_shell_names_the_php_gui_address`, with the default ports for both protocols;
  - `translations_follow_the_users_language`;
  - `form_names_outside_their_alphabet_are_not_found`: `..`, `%2e%2e` and `a.b`;
  - `forms_answer_as_forms_rs_builds_them`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `cargo test --offline --workspace`, clippy and fmt.** Expected: pass, clean.
- [ ] **Step 5: Commit.** Message: "Shell endpoints: the signed-in user's facts, catalog and
  forms for the UI".

### Task 3: The UI package, its API client, and CI

**Files:**
- Create: `ui/package.json` (`ferrowall-ui`, `"license": "BSD-2-Clause"`, `"private": true`,
  `"type": "module"`), `ui/package-lock.json`, `ui/tsconfig.json`, `ui/vite.config.ts`,
  `ui/eslint.config.js`, `ui/.prettierignore` (`dist`), and `ui/index.html`. The page holds
  `<meta name="csrf-token" content="">` exactly as `lib.rs` replaces it.
- Create: `ui/src/main.tsx` and `ui/src/api.ts`, the client (`ajaxCall` and friends in
  `opnsense.js`).
- Create: `ui/src/i18n.ts` (`t()` over `/ferrowall/translations`).
- Test: `ui/src/api.test.ts`, `ui/src/i18n.test.ts`, `ui/src/test/setup.ts` (jest-dom), and
  `ui/src/test/recorded.ts`. The last loads a recording from
  `../crates/ferrowall-api/testdata/http/<name>.json` and answers a `fetch` with its status,
  content type and body.
- Modify: `.github/workflows/ci.yml`. It gains a `ui` job: `npm ci`, `npm run lint` (prettier
  check and ESLint), `npm run typecheck`, `npm test` (it fails when no test ran, as the other
  jobs do), and `npm run build`.
- Modify: `STYLE.md`. A "UI" section gives the twin layout (Architecture), the no-HTML rule,
  and that tests replay PHP's recorded answers.
- Modify: `.gitignore` (`ui/node_modules`, `ui/dist`)

**Interfaces:**
- Produces, in `ui/src/api.ts`:
  - `export class ApiError extends Error { status: number; body: unknown }`;
  - `export async function call<T>(method: "GET" | "POST", url: string, body?: unknown): Promise<T>`.
    It sends JSON with `X-CSRFToken` from the meta tag on POST, and uses `redirect: "manual"`.
  - Signed out means an `opaqueredirect` or 401 answer. The client then calls
    `window.location.assign("/?url=" + encodeURIComponent(location.pathname + location.search + location.hash))`
    and its promise never settles. This is `doAuth()`'s `/?url=` round trip, which the login
    page already honours.
  - Any other status ≥ 400 throws `ApiError`.
- Produces, in `ui/src/i18n.ts`:
  - `export function useTranslations(): (msgid: string) => string`;
  - `export function TranslationsProvider(props: { children: ReactNode }): JSX.Element`.
    It loads the catalog once. Until it has, and when it fails, `t` is the identity.

- [ ] **Step 1: Install.** `npm install --offline` the exact versions in Tech Stack. Expected:
  installs with no network. Otherwise stop and ask, listing what is missing.
- [ ] **Step 2: Write the failing tests:**
  - `a_post_carries_the_csrf_token`;
  - `a_signed_out_answer_goes_to_the_login_page_and_back`. It covers the manual redirect and
    the 401, and the target keeps the path, query and fragment;
  - `an_error_answer_throws_with_its_status`, replayed from `api_session_denied.json`;
  - `t_translates_and_falls_back_to_the_msgid`.
- [ ] **Step 3: Run `npm test`.** Expected: fail.
- [ ] **Step 4: Implement.** Then add the CI job and the STYLE.md section.
- [ ] **Step 5: Run `npm run lint`, `npm run typecheck`, `npm test` and `npm run build`.**
  Expected: all pass. `dist/index.html` keeps the empty `csrf-token` meta.
- [ ] **Step 6: Commit and push.** Message: "UI: the package, its API client and translations,
  with a UI job in CI". Confirm CI's four jobs pass.

### Task 4: The shell: menu, search, routing, and pages that open in the PHP GUI

**Files:**
- Create: `ui/src/shell/{Shell.tsx, Menu.tsx, MenuSearch.tsx, Breadcrumbs.tsx, PhpGuiPage.tsx}`
- Create: `ui/src/navigation.ts` and `ui/src/pages.ts`. The registry is empty in this plan and
  the area plans fill it.
- Create: `ui/src/theme.ts`. MUI's light and dark schemes follow the browser.
- Test: `ui/src/shell/*.test.tsx` and `ui/src/navigation.test.ts`

**Interfaces:**
- Consumes: `/api/core/menu/tree`, `/api/core/menu/search`, `/ferrowall/shell`, Task 3's
  `call` and `t`.
- Produces:
  - `ui/src/pages.ts`:
    - `export type Page = ComponentType<{ tab: string }>`;
    - `export const pages: ReadonlyMap<string, LazyExoticComponent<Page>>`;
    - `export function pageFor(pathname: string): LazyExoticComponent<Page> | undefined`.
      It matches exactly after dropping one trailing `/`.
  - `ui/src/navigation.ts`:
    - `export type Destination = { kind: "page"; path: string; tab: string } | { kind: "server"; url: string } | { kind: "php"; url: string }`;
    - `export function destination(menuUrl: string, shell: ShellFacts): Destination`:
      - a registered path is `page`, its fragment the tab;
      - `/index.php?logout` is `server`, a full navigation to ferrowall;
      - anything else is `php`:
        `${shell.php_gui.protocol}://${location.hostname}:${shell.php_gui.port}${menuUrl}`;
    - `export function useLocation(): { path: string; tab: string }`, over `popstate`;
    - `export function navigate(path: string, tab?: string): void`, through `pushState`.
  - `ShellFacts`: the TypeScript shape of `/ferrowall/shell`.
  - `MenuEntry`: the shape `MenuController::menuToArray()` gives
    (`Id, VisibleName, Url, CssClass, Selected, Children, isVisible`).
- **Behaviour** (`views/layouts/default.volt` and the menu JS):
  - The sidebar shows the visible tree, the current entry selected and its parents open.
  - A `php` entry opens in a new tab and carries an open-in-new icon.
  - The search finds entries as you type, from `/api/core/menu/search`.
  - The breadcrumbs are the selected path's names, joined as the stock page title:
    `System: Settings: Cron`.
  - The header shows `hostname` and `user`.
  - Opening a path with no page shows `PhpGuiPage`, never a blank page:
    - its title from the menu;
    - one line: "This page opens in the PHP GUI.";
    - a button to the `php` destination.
  - Each page renders inside an error boundary. A thrown page shows the error and keeps the
    menu.

- [ ] **Step 1: Write the failing tests**, replaying the recorded menu answers
  (`testdata/goldens/menu.php.json`, `api_session_menu_search.json`):
  - `the_menu_shows_the_visible_tree`;
  - `menu_urls_open_where_they_belong`. It covers a registered page with `#tab`, an
    unregistered core page, a plugin URL, `/index.php?logout`, and a URL with a query string;
  - `the_breadcrumbs_name_the_selected_path`;
  - `the_search_lists_matching_entries`;
  - `a_path_with_no_page_offers_the_php_gui`;
  - `a_page_that_throws_keeps_the_menu`;
  - `back_and_forward_restore_the_page_and_tab`.
- [ ] **Step 2: Run `npm test`.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `npm run lint`, `npm run typecheck`, `npm test` and `npm run build`.**
  Expected: pass.
- [ ] **Step 5: Commit.** Message: "UI shell: the menu, search, breadcrumbs and routing on
  OPNsense's URLs; other pages open in the PHP GUI".

### Task 5: Fields and the settings form

**Files:**
- Create: `ui/src/forms/{types.ts, Field.tsx, ModelForm.tsx, model.ts, markup.tsx, useForm.ts}`
- Extend: `testdata/http/cases.json` with `hasync_get`, `hasync_set_invalid` and
  `hasync_set_ok` (undone by a second set of the original values), recorded with `http.sh` on
  the throwaway.
- Test: `ui/src/forms/*.test.tsx`

**Interfaces:**
- Consumes: `/ferrowall/forms/...` (Task 2), and Task 3's `call` and `t`.
- Produces:
  - `types.ts`: the shapes `forms::form` and `forms::form_grid` give (`FormDefinition`,
    `FieldDefinition`, `FormGrid`), and `Option { value: string; label: string }`.
  - `useForm(vendor: string, module: string, name: string): FormDefinition | Error | undefined`.
  - `model.ts`, the twins of `mapDataToFormUI` and `getFormData` in `opnsense.js`:
    - `export function fromModel(data: unknown, root: string): Record<string, FieldValue>`;
    - `export function toModel(values: Record<string, FieldValue>, root: string): unknown`.
    - `FieldValue` is `string | string[] | boolean`. Option objects `{key: {value, selected}}`
      become the selected keys plus the labels kept for the field.
    - Escaped text is decoded as the stock `htmlDecode` does, once.
  - `markup.tsx`: `export function Markup(props: { html: string }): JSX.Element`.
    - It parses with `DOMParser` and renders only `a[href]` (http, https, or a relative
      path), `b`, `strong`, `i`, `em`, `code`, `br`, `p`, `ul`, `ol` and `li`.
    - Every other element becomes its text. Attributes other than `href` are dropped.
  - `Field.tsx`: `export function Field(props: { field: FieldDefinition; value: FieldValue; options?: Option[]; error?: string; onChange(value: FieldValue): void }): JSX.Element`.
    - The types are the 26.7 set: `text`, `textbox`, `password`, `checkbox`, `dropdown`,
      `select_multiple` (the `tokenize` style allows free entries), `info`, `hidden`,
      `datetime` and `color`.
    - `header` and `subheader` start sections, and `ignore` renders nothing.
    - An unknown type renders as a read-only text field with its type named, never a crash.
    - Help shows when the form's "full help" toggle is on, and the hint is the placeholder.
  - `ModelForm.tsx`: `export function ModelForm(props: { form: FormDefinition; root: string; get: string; set: string; apply?: string }): JSX.Element`.
    - The base form view, with `saveFormToEndpoint`, `handleFormValidation` and the
      reconfigure button's `ajaxCall`.
    - It has tabs when the form has tabs, and an advanced toggle when any field is advanced.
    - Save posts `toModel()`. On `{"result":"failed","validations":{…}}` the messages go
      under their fields.
    - Apply runs only after a successful save, and shows progress until its answer.

- [ ] **Step 1: Record** the three `hasync` cases on the throwaway. The body of
  `hasync_set_ok` is the request the stock `/ui/core/hasync` page sends when saved unchanged.
  Capture it in Chrome on the throwaway, then write it into `cases.json`.
- [ ] **Step 2: Write the failing tests**, replaying them with the installed
  `hasyncSettings` form:
  - `the_form_shows_the_recorded_values`: dropdown selection, `select_multiple` and
    checkboxes;
  - `saving_posts_what_the_stock_form_posts`. It compares with the request body PHP's form
    sends, which is the `hasync_set_ok` body from Step 1;
  - `validation_messages_appear_under_their_fields`;
  - `a_validation_error_on_a_hidden_field_is_shown`;
  - `an_escaped_value_shows_and_saves_as_typed`. `a &amp; &lt;b&gt;` shows as `a & <b>` and
    is posted as `a & <b>`;
  - `help_markup_keeps_links_and_drops_scripts`, which also drops `javascript:` hrefs and
    `onclick`;
  - `an_unknown_field_type_still_renders`;
  - `apply_runs_only_after_a_successful_save`.
- [ ] **Step 3: Run `npm test`.** Expected: fail.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run `npm run lint`, `npm run typecheck`, `npm test` and `npm run build`.**
  Expected: pass.
- [ ] **Step 6: Commit.** Message: "UI forms: fields and the settings form from the installed
  form XML, as mapDataToFormUI and saveFormToEndpoint do, checked against recorded hasync
  answers".

### Task 6: The grid

**Files:**
- Create: `ui/src/grid/{ModelGrid.tsx, EditDialog.tsx, search.ts}`
- Test: `ui/src/grid/*.test.tsx`

**Interfaces:**
- Consumes: Task 5's `Field`, `fromModel`, `toModel` and `useForm`, and the
  `/ferrowall/forms/.../grid/<id>` endpoint.
- Produces:
  - `search.ts`:
    - `export interface SearchRequest { current: number; rowCount: number; sort: Record<string, "asc" | "desc">; searchPhrase: string }`;
    - `export interface SearchResult<Row> { rows: Row[]; rowCount: number; total: number; current: number }`.
    - The request body matches what the 26.7 grid wrapper posts. Read it on the throwaway and
      cite it.
  - `ModelGrid.tsx`: `export function ModelGrid(props: { grid: FormGrid; dialog: FormDefinition; root: string; endpoints: { search: string; get: string; add?: string; set?: string; del?: string; toggle?: string }; apply?: string }): JSX.Element`.
    It is the `UIBootgrid` twin:
    - paging, rows per page, sort by column, and the search box;
    - a toggle column for `boolean` columns with a toggle endpoint;
    - add, edit, clone and delete through the edit dialog. Delete asks first;
    - multi-select delete;
    - apply, as in Task 5.
    The columns, their order and visibility come from the grid definition.

- [ ] **Step 1: Write the failing tests**, replaying the recorded `cron_*` answers with the
  installed `Cron/dialogEdit` form and its grid:
  - `the_grid_shows_the_recorded_rows`;
  - `paging_and_sorting_post_what_the_stock_grid_posts`, against
    `cron_search_page.json` and `cron_search_desc.json`, and those cases' bodies in
    `cases.json`. Check one of them against the stock `/ui/cron` page's request in Chrome on
    the throwaway, and fix the case if the two differ;
  - `the_search_phrase_is_sent`;
  - `a_description_with_an_ampersand_shows_as_typed` (`cron_search_ampersand.json`);
  - `the_edit_dialog_shows_the_recorded_job`;
  - `an_invalid_add_shows_its_messages_in_the_dialog` (`cron_add_invalid.json`);
  - `toggle_and_delete_call_their_endpoints`;
  - `an_empty_search_says_so` (`cron_search_empty.json`).
- [ ] **Step 2: Run `npm test`.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `npm run lint`, `npm run typecheck`, `npm test` and `npm run build`.**
  Expected: pass.
- [ ] **Step 5: Commit.** Message: "UI grid: search, paging, sorting, toggles and the edit
  dialog, as UIBootgrid does, checked against recorded cron answers".

### Task 7: The login page in the UI's style, translated

**Files:**
- Modify: `crates/ferrowall-api/src/www/authgui.rs`, the login page.
- Test: `crates/ferrowall-api/tests/http/login.rs`

**Interfaces:**
- Keeps everything Plan 3 fixed: the field names `usernamefld`, `passwordfld`,
  `button[name=login]`, the hidden CSRF field, and every status and redirect.
- Changes only the page:
  - an inline `<style>` with the UI theme's colours, light and dark by
    `prefers-color-scheme`, and no external file;
  - the page title as the stock login page writes it, with the hostname;
  - the labels and the error text are `authgui.inc`'s msgids, translated with the system
    language (no user is known yet).

- [ ] **Step 1: Write the failing tests:**
  - `the_login_page_keeps_the_stock_field_names`;
  - `the_login_page_is_in_the_system_language`, with `system/language` set to `de_DE` against
    the test catalog;
  - `the_login_page_title_names_the_host`;
  - `a_failed_login_shows_the_translated_error`.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run `cargo test --offline --workspace`, clippy and fmt.** Expected: pass,
  clean, and the recorded login cases unchanged.
- [ ] **Step 5: Commit.** Message: "Login page: the UI's look and the system language, with
  the stock field names".

### Task 8: The menu, compared with the stock GUI on the throwaway

**Files:**
- Create: `tools/parity/src/menu.js` and `tools/parity/bin/menu.mjs`
- Test: `tools/parity/test/menu.test.js`
- Modify: `tools/parity/README.md` ("Menu"), and `README.md` (Status, and how to build and
  serve the UI)

**Interfaces:**
- `menu.js` exports `readMenu(page, side)`. It gives `[{ path: string[], url: string }]` in
  menu order:
  - for the stock GUI, from its sidebar's DOM;
  - for ferrowall, from its `Menu`.
- `menu.js` also exports `compareMenus(php, rust) -> string[]`, the differences: missing,
  extra, renamed, a different URL, a different order.
- `bin/menu.mjs --php … --rust … [--user name]` signs in to both as `session.js` does and
  exits non-zero on any difference.

- [ ] **Step 1: Write the failing tests:** `a_missing_entry_is_a_difference`,
  `a_renamed_entry_is_a_difference`, `a_different_url_is_a_difference`,
  `order_within_a_section_matters`, and `identical_menus_have_no_differences`. Run
  `npm test`. Expected: fail.
- [ ] **Step 2: Implement.** Run `npm test` and `npm run lint`. Expected: pass.
- [ ] **Step 3: Deploy on the throwaway.**
  1. Build `ferrowall` for FreeBSD as Plan 3 Task 9 did, and `npm run build` the UI.
  2. Copy both to the guest.
  3. Run `ferrowall --listen 0.0.0.0:443 --no-tls --ui <dist>`.
  4. Run `http_setup.php` so the `limited` and `deutsch` users exist.
- [ ] **Step 4: Compare.** Run `node bin/menu.mjs` as `root`, `limited` and `deutsch`.
  Expected: no differences for any of them, so the ACL's trimming and the German names both
  match.
- [ ] **Step 5: Check by hand in Chrome, as root.**
  - An unported page opens the PHP GUI's address for that page.
  - `/ui/core/firmware#status` reached directly shows the PHP GUI page offer with its title.
  - Sign-out returns to the login page.
  - The login page and the shell follow the browser's dark mode.
  - Waiting out a one-minute `session_timeout`, set on the throwaway only, then clicking a
    menu entry goes to the login page, and back to that entry after signing in.
- [ ] **Step 6: Update README Status.** One line: the UI shell serves the full menu in the
  user's language, settings forms and grids are ready for the areas, and every page not
  ported yet opens in the PHP GUI.
- [ ] **Step 7: Commit and push.** Message: "Parity: the menu compared with the stock GUI as
  root, a limited user and a German user". The body gives the three runs' results. Push
  `rebuild`, confirm CI's four jobs pass, then run `scratch.sh reset`.
