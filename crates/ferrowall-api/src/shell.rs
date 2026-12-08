//! ferrowall's own endpoints for its UI, under `/ferrowall/`. They have no PHP twin: the stock
//! GUI renders these into its pages on the server, and ferrowall's UI reads them instead.
//!
//! - `shell`: the signed-in user, the host, the language, and where the PHP GUI listens;
//! - `menu`: the sidebar, as the stock layout draws it;
//! - `translations`: the user's catalog, for the UI's own texts;
//! - `forms/<Vendor>/<Module>/<name>` and `…/grid/<id>`: `getForm()` and `getFormGrid()`.
//!
//! They need a signed-in session but no page privilege: they serve the installed package's
//! definitions, the same for every user, and the data behind them stays behind the ACL.

use std::net::IpAddr;

use bytes::Bytes;
use ferrowall_model::{Document, Element};
use http_body_util::Full;
use hyper::{Method, Response, StatusCode};
use serde_json::{json, Map, Value};

use crate::base::controller_root::{language, signed_in};
use crate::core::menu::Viewer;
use crate::menu::{Entry, MenuSystem};
use crate::mvc::response::json;
use crate::mvc::session::Session;
use crate::{forms, AppState};

/// What a request to `/ferrowall/` brings.
pub(crate) struct Request<'a> {
    pub method: &'a Method,
    pub path: &'a str,
    pub uri: &'a str,
    pub remote: IpAddr,
}

/// The answer to `request`, with `session` renewed or, when expired, signed out.
pub(crate) fn answer(
    state: &AppState,
    doc: &Document,
    session: Option<&mut Session>,
    request: &Request,
) -> Response<Full<Bytes>> {
    let Some(session) = signed_in(state, doc, session, request.uri, request.remote) else {
        return reply(
            StatusCode::UNAUTHORIZED,
            &json!({"status": 401, "message": "Authentication Failed"}),
        );
    };
    let user = session.username().unwrap_or_default().to_string();
    let should_change_password = session.flag("user_shouldChangePassword");
    let language = language(doc, Some(&user));
    let catalog = state.catalog(&language);
    let segments: Vec<&str> = request
        .path
        .trim_start_matches("/ferrowall/")
        .split('/')
        .collect();
    let named = segments.iter().all(|segment| is_name(segment));
    let found = match (request.method == Method::GET && named, segments.as_slice()) {
        (true, ["shell"]) => Some(shell(state, doc, &user, &language)),
        (true, ["menu"]) => {
            let viewer = Viewer {
                user: &user,
                remote: request.remote,
                should_change_password,
                catalog: &catalog,
            };
            Some(sidebar(state, doc, viewer))
        }
        (true, ["translations"]) => Some(Value::Object(
            catalog
                .entries()
                .map(|(msgid, msgstr)| (msgid.to_string(), Value::String(msgstr.to_string())))
                .collect::<Map<_, _>>(),
        )),
        (true, ["forms", vendor, module, name]) => forms::form(
            &state.app_dir,
            &format!("{vendor}/{module}"),
            name,
            &catalog,
        )
        .ok(),
        (true, ["forms", vendor, module, name, "grid", id]) => forms::form_grid(
            &state.app_dir,
            &format!("{vendor}/{module}"),
            name,
            Some(id),
            None,
            &catalog,
        )
        .ok(),
        // getFormGrid($form, $grid_id, $root): the column ids cut after `root`.
        (true, ["forms", vendor, module, name, "grid", id, root]) => forms::form_grid(
            &state.app_dir,
            &format!("{vendor}/{module}"),
            name,
            Some(id),
            Some(root),
            &catalog,
        )
        .ok(),
        _ => None,
    };
    match found {
        Some(value) => reply(StatusCode::OK, &value),
        None => reply(
            StatusCode::NOT_FOUND,
            &json!({"errorMessage": "Endpoint not found"}),
        ),
    }
}

/// The sidebar as the stock layout shows `ControllerBase`'s whole menu.
/// `base_menu_system.volt` makes a top-level entry with children, or a second-level entry
/// without a URL, a section; any other entry is a link, drawn when it is external or the
/// user may open its page. The layout's script then removes the sections left with nothing
/// in them. Each entry says whether it shows in `isVisible`; a link's own children, which
/// are never drawn, come along for finding the selected entry.
fn sidebar(state: &AppState, doc: &Document, viewer: Viewer) -> Value {
    let system = MenuSystem::load(&state.app_dir, &state.www_dir, doc, viewer.user);
    let acl = state.acl();
    let link = |entry: &Entry| {
        entry.text("IsExternal") == "Y"
            || acl.is_page_accessible(
                doc,
                viewer.user,
                viewer.remote,
                entry.text("Url"),
                viewer.should_change_password,
            )
    };
    Value::Array(
        system
            .items("", viewer.catalog)
            .iter()
            .map(|entry| drawn(entry, 0, &link))
            .collect(),
    )
}

/// One entry of the sidebar and its children, each with `isVisible`.
fn drawn(entry: &Entry, depth: usize, link: &dyn Fn(&Entry) -> bool) -> Value {
    let children: Vec<Value> = entry
        .children
        .iter()
        .map(|child| drawn(child, depth + 1, link))
        .collect();
    let section = match depth {
        0 => !entry.children.is_empty(),
        1 => entry.text("Url").is_empty(),
        _ => false,
    };
    let visible = if section {
        children
            .iter()
            .any(|child| child["isVisible"] == Value::Bool(true))
    } else {
        link(entry)
    };
    let mut fields = entry.fields.clone();
    fields.insert("Children".into(), Value::Array(children));
    fields.insert("isVisible".into(), Value::Bool(visible));
    Value::Object(fields)
}

/// A path segment naming a vendor, module, form or grid: letters, digits and `_`.
fn is_name(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// JSON as is: the UI shows text as text, and form help only through its sanitizer.
pub(crate) fn reply(status: StatusCode, value: &Value) -> Response<Full<Bytes>> {
    let mut answer = json(status, value, false);
    answer.headers_mut().insert(
        hyper::header::CACHE_CONTROL,
        hyper::header::HeaderValue::from_static("no-store"),
    );
    answer
}

/// `hostname.domain`, as the stock page title names the system; the hostname alone without
/// a domain.
pub(crate) fn host_name(doc: &Document) -> String {
    let system = doc.root.child("system");
    let text = |name: &str| {
        system
            .and_then(|system| system.child(name))
            .map(Element::text)
            .unwrap_or_default()
    };
    let (hostname, domain) = (text("hostname"), text("domain"));
    if domain.is_empty() {
        hostname
    } else {
        format!("{hostname}.{domain}")
    }
}

/// The update guard's facts: the installed and verified versions, the menu's pages and the
/// legacy pages that stand on a changed file (paths only), and the message saying why.
fn guard_facts(state: &crate::AppState, doc: &Document, user: &str) -> Value {
    use crate::guard::pages::Target;
    let snapshot = state.guard.snapshot();
    let mut readonly = std::collections::BTreeSet::new();
    if !snapshot.changed.is_empty() {
        let menu = MenuSystem::load(&state.app_dir, &state.www_dir, doc, user);
        let mut urls = Vec::new();
        collect_urls(&menu.items("", &Default::default()), &mut urls);
        urls.extend(
            crate::www::legacy::pages()
                .iter()
                .map(|page| format!("/{}", page.name)),
        );
        for url in urls {
            let path = url.split(['?', '#']).next().unwrap_or("").to_string();
            let target = if path.starts_with("/ui/") {
                Target::Ui(&path)
            } else if let Some(name) = path
                .strip_prefix('/')
                .and_then(|name| name.strip_suffix(".php"))
            {
                Target::Legacy(name)
            } else {
                continue;
            };
            if snapshot.guarded(&state.guard.files(target)) {
                readonly.insert(path.clone());
            }
        }
    }
    json!({
        "installed": snapshot.installed,
        "verified": snapshot.verified,
        "readonly": readonly.into_iter().collect::<Vec<_>>(),
        "message": crate::guard::state::message(&snapshot),
    })
}

fn collect_urls(entries: &[Entry], out: &mut Vec<String>) {
    for entry in entries {
        let url = entry.text("Url");
        if !url.is_empty() {
            out.push(url.to_string());
        }
        collect_urls(&entry.children, out);
    }
}

/// The shell's facts: the user, `hostname.domain` as the stock page title shows it, the
/// language, the PHP GUI's `system/webgui` protocol and port (the protocol's own when
/// empty), and the core's version and product details (`opnsense-version`), which some
/// volts render from.
fn shell(state: &crate::AppState, doc: &Document, user: &str, language: &str) -> Value {
    let system = doc.root.child("system");
    let text = |parent: Option<&Element>, name: &str| {
        parent
            .and_then(|parent| parent.child(name))
            .map(Element::text)
            .unwrap_or_default()
    };
    let host = host_name(doc);
    let webgui = system.and_then(|system| system.child("webgui"));
    let protocol = match text(webgui, "protocol").as_str() {
        "http" => "http",
        _ => "https",
    };
    let core = crate::core::firmware::core_version(state);
    let port = match text(webgui, "port") {
        port if port.is_empty() => if protocol == "http" { "80" } else { "443" }.to_string(),
        port => port,
    };
    json!({
        "user": user,
        "hostname": host,
        "language": language,
        "php_gui": {"protocol": protocol, "port": port},
        "product_version": crate::php::string(&core["product_version"]),
        // What License shows (license.volt's product_* variables).
        "product": {
            "name": crate::php::string(&core["product_name"]),
            "website": crate::php::string(&core["product_website"]),
            "copyright_years": crate::php::string(&core["product_copyright_years"]),
            "copyright_owner": crate::php::string(&core["product_copyright_owner"]),
        },
        // The update guard: the pages read-only here, and why.
        "guard": guard_facts(state, doc, user),
        // The layout's `data-favorites`: the user's menu favourites as stored.
        "favorites": crate::menu::favorites(doc, user)
            .into_iter()
            .map(|(_, url)| url)
            .collect::<Vec<Value>>(),
    })
}
