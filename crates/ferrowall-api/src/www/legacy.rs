//! The legacy pages' data and saves, at `/ferrowall/www/<page>`: the page's own access check
//! (its privilege, as for the page itself), the CSRF check on a POST, and the page's handler.
//! A save is the page's validation and its writes to the config, then `write_config()` (the
//! config locked, a revision, saved), then the page's backend steps in order, each through an
//! OPNsense entry point, every failure collected and reported after the save.

use std::path::Path;
use std::process::Command;

use ferrowall_model::gettext::Catalog;
use ferrowall_model::{Config, Document, Element, Error, Node};
use serde_json::{json, Value};

use crate::backend::configdp;
use crate::AppState;

/// What a page's handlers work with: the config, the system, and the caller's language.
pub struct Visit<'a> {
    pub state: &'a AppState,
    pub doc: &'a mut Document,
    pub catalog: &'a Catalog,
}

/// What a POST comes to.
pub enum Saved {
    /// Written: the page's message (its msgid, translated in the language the saved config
    /// gives the user, as the page shows it after its redirect) and the backend steps.
    Done {
        message: &'static str,
        steps: Vec<Step>,
    },
    /// Refused, with the page's input errors in its order; nothing is written or run.
    Invalid(Vec<String>),
}

/// One backend step of a save, by the name a failure is reported under.
pub struct Step {
    pub name: String,
    pub run: StepKind,
}

pub enum StepKind {
    /// A configd action, its parameters quoted.
    Configd(String),
    /// `pluginctl -c <hook>`, run directly (configd has no generic action for it).
    Pluginctl(&'static str),
    /// `ferrowall configure <step>` (port/files/ferrowall-configure.php).
    Configure(&'static str),
}

impl Step {
    pub fn configd(action: &str, params: &[&str]) -> Step {
        let event = configdp(action, params);
        Step {
            name: event.clone(),
            run: StepKind::Configd(event),
        }
    }

    pub fn pluginctl(hook: &'static str) -> Step {
        Step {
            name: format!("pluginctl -c {hook}"),
            run: StepKind::Pluginctl(hook),
        }
    }

    pub fn configure(step: &'static str) -> Step {
        Step {
            name: format!("ferrowall configure {step}"),
            run: StepKind::Configure(step),
        }
    }
}

/// A legacy page: its GET (the page's data) and its POST (the save).
pub struct Page {
    /// The page's file, `system_general.php`.
    pub name: &'static str,
    pub get: fn(&Visit) -> Result<Value, Error>,
    pub post: fn(&mut Visit, &Value) -> Saved,
}

/// Every legacy page ferrowall answers.
pub fn pages() -> &'static [Page] {
    &[super::system_general::PAGE]
}

pub fn page(name: &str) -> Option<&'static Page> {
    pages().iter().find(|page| page.name == name)
}

/// The page's GET, read from the current config.
pub fn get(state: &AppState, page: &Page, catalog: &Catalog) -> Result<Value, Error> {
    let mut doc = Config::open(&state.config_path)?.document;
    let visit = Visit {
        state,
        doc: &mut doc,
        catalog,
    };
    (page.get)(&visit)
}

/// The page's POST: validated against the locked config, written, then its steps run.
pub fn post(
    state: &AppState,
    page: &Page,
    user: &str,
    catalog: &Catalog,
    posted: &Value,
    revision: &ferrowall_model::Revision,
) -> Result<Value, Error> {
    let mut config = Config::open(&state.config_path)?;
    config.lock()?;
    let mut doc = config.document.clone();
    let mut visit = Visit {
        state,
        doc: &mut doc,
        catalog,
    };
    match (page.post)(&mut visit, posted) {
        Saved::Invalid(errors) => {
            config.unlock()?;
            Ok(json!({"result": "failed", "input_errors": errors}))
        }
        Saved::Done { message, steps } => {
            let language = crate::base::controller_root::language(&doc, Some(user));
            regroup(&mut doc.root);
            config.document = doc;
            config.save(revision)?;
            let message = state.catalog(&language).gettext(message).to_string();
            let failed: Vec<String> = steps
                .iter()
                .filter(|step| !run(state, step))
                .map(|step| step.name.clone())
                .collect();
            Ok(json!({"result": "saved", "savemsg": message, "failed_steps": failed}))
        }
    }
}

/// One step; `false` when it failed.
fn run(state: &AppState, step: &Step) -> bool {
    use ferrowall_model::Backend;
    match &step.run {
        StepKind::Configd(event) => state.configd.configd_run(event).is_ok(),
        StepKind::Configure(name) => state.configd.configure(name).is_ok(),
        StepKind::Pluginctl(hook) => pluginctl(&state.pluginctl, hook),
    }
}

fn pluginctl(program: &Path, hook: &str) -> bool {
    Command::new(program)
        .args(["-c", hook])
        .status()
        .is_ok_and(|status| status.success())
}

/// What `write_config()` does to the whole config, writing it from PHP's array: repeated
/// elements, one list in the array, come out together at the first one's place.
fn regroup(element: &mut Element) {
    let mut grouped: Vec<Node> = Vec::with_capacity(element.children.len());
    for node in std::mem::take(&mut element.children) {
        if let Node::Element(child) = &node {
            let last = grouped
                .iter()
                .rposition(|kept| matches!(kept, Node::Element(other) if other.name == child.name));
            if let Some(last) = last {
                grouped.insert(last + 1, node);
                continue;
            }
        }
        grouped.push(node);
    }
    for node in &mut grouped {
        if let Node::Element(child) = node {
            regroup(child);
        }
    }
    element.children = grouped;
}

/// The config's section `name` at the top, created at the end when missing.
pub fn section<'a>(doc: &'a mut Document, name: &str) -> &'a mut Element {
    if doc.root.child(name).is_none() {
        doc.root.append_element(name);
    }
    doc.root.child_mut(name).expect("the section was just made")
}

/// `$section[$key] = $value`: the first such element keeps its place, others go; a new key
/// goes at the end, as PHP's config array writes it back.
pub fn set(section: &mut Element, key: &str, value: &str) {
    set_list(section, key, &[value.to_string()]);
}

/// `$section[$key] = [$values…]`: the elements at the first one's place, or at the end;
/// an empty list writes one empty element, as PHP's array does.
pub fn set_list(section: &mut Element, key: &str, values: &[String]) {
    let named = |node: &Node| matches!(node, Node::Element(element) if element.name == key);
    let at = section.children.iter().position(named);
    section.children.retain(|node| !named(node));
    let mut elements: Vec<Node> = values
        .iter()
        .map(|value| {
            let mut element = Element::new(key);
            element.set_text(value);
            Node::Element(element)
        })
        .collect();
    if elements.is_empty() {
        elements.push(Node::Element(Element::new(key)));
    }
    let at = at
        .unwrap_or(section.children.len())
        .min(section.children.len());
    section.children.splice(at..at, elements);
}

/// `unset($section[$key])`.
pub fn unset(section: &mut Element, key: &str) {
    section
        .children
        .retain(|node| !matches!(node, Node::Element(element) if element.name == key));
}

/// `isset($section[$key])`.
pub fn isset(section: &Element, key: &str) -> bool {
    section.child(key).is_some()
}

/// The values of every `key` element, as PHP's config array lists them.
pub fn values(section: &Element, key: &str) -> Vec<String> {
    section.children_named(key).map(Element::text).collect()
}

/// What the endpoint was asked: the page, how, and by whom.
pub(crate) struct Request<'a> {
    pub method: &'a hyper::Method,
    pub path: &'a str,
    pub uri: &'a str,
    pub remote: std::net::IpAddr,
    pub csrf_header: Option<&'a str>,
    pub body: &'a [u8],
}

/// `/ferrowall/www/<page>`: signed in, allowed the page, the CSRF token on a POST, then the
/// page's GET or POST. Run off the request workers, as the config lock may be waited for.
pub(crate) fn answer(
    state: &AppState,
    doc: &Document,
    session: Option<&mut crate::mvc::session::Session>,
    request: &Request,
) -> hyper::Response<http_body_util::Full<bytes::Bytes>> {
    use crate::base::controller_root::{language, signed_in};
    use crate::shell::reply;
    use hyper::StatusCode;
    let refuse = |status: StatusCode, message: &str| {
        reply(
            status,
            &json!({"status": status.as_u16(), "message": message}),
        )
    };
    let Some(session) = signed_in(state, doc, session, request.uri, request.remote) else {
        return refuse(StatusCode::UNAUTHORIZED, "Authentication Failed");
    };
    let name = request.path.trim_start_matches("/ferrowall/www/");
    let Some(page) = page(name) else {
        return refuse(StatusCode::NOT_FOUND, "Endpoint not found");
    };
    let user = session.username().unwrap_or_default().to_string();
    let allowed = user == "root"
        || state.acl().is_page_accessible(
            doc,
            &user,
            request.remote,
            &format!("/{name}"),
            session.flag("user_shouldChangePassword"),
        );
    if !allowed {
        return refuse(StatusCode::FORBIDDEN, "Forbidden");
    }
    let catalog = state.catalog(&language(doc, Some(&user)));
    let answered = if *request.method == hyper::Method::GET {
        get(state, page, &catalog)
    } else if *request.method == hyper::Method::POST {
        if !crate::mvc::security::check_form_token(session, None, request.csrf_header) {
            return refuse(StatusCode::FORBIDDEN, "CSRF check failed");
        }
        let Ok(posted) = serde_json::from_slice::<Value>(request.body) else {
            return refuse(StatusCode::BAD_REQUEST, "Invalid JSON syntax");
        };
        let revision = ferrowall_model::Revision {
            username: format!("{user}@{}", request.remote),
            uri: format!("/{name}"),
            extra: Vec::new(),
            description: None,
            api_token: None,
        };
        post(state, page, &user, &catalog, &posted, &revision)
    } else {
        return refuse(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed");
    };
    match answered {
        Ok(value) => reply(StatusCode::OK, &value),
        Err(err) => {
            ferrowall_model::syslog::log(
                ferrowall_model::syslog::Facility::Local4,
                ferrowall_model::syslog::Severity::Error,
                "ferrowall",
                &format!("{name}: {err}"),
            );
            refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Unexpected error, check log for details",
            )
        }
    }
}
