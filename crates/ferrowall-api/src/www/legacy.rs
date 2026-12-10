//! The legacy pages' data and saves, at `/ferrowall/www/<page>`: the page's own access check
//! (its privilege, as for the page itself), the CSRF check on a POST, and the page's handler.
//! A save is the page's validation and its writes to the config, then `write_config()` (the
//! config locked, a revision, saved), then the page's backend steps in order, each through an
//! OPNsense entry point, every failure collected and reported after the save.

use std::cell::RefCell;
use std::collections::HashMap;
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
    /// The request's `Host` header (`$_SERVER['HTTP_HOST']`).
    pub host: &'a str,
    /// The request's `User-Agent` header (`$_SERVER['HTTP_USER_AGENT']`).
    pub user_agent: Option<&'a str>,
    /// `Config::getRevisionContext()` for the request: who saves, from where, at what URI.
    pub revision: ferrowall_model::Revision,
    /// The signed-in user (`$_SESSION['Username']`), empty for a GET.
    pub user: &'a str,
    /// `$_GET`: the page's query.
    pub query: Value,
    /// `$_SERVER['REMOTE_ADDR']`.
    pub remote: Option<std::net::IpAddr>,
    /// The session's `user_shouldChangePassword`.
    pub should_change_password: bool,
    /// configd's answers to the page's `prefetch`, asked before the config was locked.
    prefetched: HashMap<String, String>,
    /// The first configd failure: the request's error, so nothing is decided on an answer
    /// that never came.
    failure: RefCell<Option<Error>>,
}

impl Visit<'_> {
    /// configd's answer to `event`: the one fetched before the lock, or asked now. On a
    /// failure the answer is empty and the request fails once the page returns.
    pub fn configd(&self, event: &str) -> String {
        use ferrowall_model::Backend;
        if let Some(found) = self.prefetched.get(event) {
            return found.clone();
        }
        match self.state.configd.configd_run(event) {
            Ok(answer) => answer,
            Err(err) => {
                self.failure.borrow_mut().get_or_insert(err);
                String::new()
            }
        }
    }

    fn failed(&self) -> Option<Error> {
        self.failure.borrow_mut().take()
    }
}

/// What a POST comes to.
pub enum Saved {
    /// Written: the page's message (its msgid and `sprintf()` arguments, translated in the
    /// language the saved config gives the user, as the page shows it after the save), the
    /// backend steps, and what else the page answers (a reload address).
    Done {
        message: &'static str,
        args: Vec<String>,
        steps: Vec<Step>,
        extra: serde_json::Map<String, Value>,
    },
    /// Refused, with the page's input errors in its order; nothing is written or run.
    Invalid(Vec<String>),
    /// A page that answers its own way: the config written only when it calls
    /// `write_config()`, then its steps run, the failed ones added to `answer`.
    Page {
        answer: Value,
        write: Option<Write>,
        steps: Vec<Step>,
    },
    /// A page that writes more than once, with steps between (diag_backup.php's restore):
    /// handed the locked config, it saves (which unlocks), locks again and runs its steps as
    /// it needs, and answers its own way.
    Custom(Custom),
}

/// [`Saved::Custom`]'s work: the locked config, the server, and the request's revision.
pub type Custom =
    Box<dyn FnOnce(&mut Config, &AppState, &ferrowall_model::Revision) -> Result<Value, Error>>;

/// A page's `write_config()`: with no description (the revision's default, "`<uri>` made
/// changes") or with its own.
pub enum Write {
    Default,
    Described(String),
}

/// One backend step of a save, by the name a failure is reported under.
pub struct Step {
    pub name: String,
    pub run: StepKind,
}

pub enum StepKind {
    /// A configd action, its parameters quoted.
    Configd(String),
    /// A configd action run detached (`configd_run($action, true)`), not waited for.
    ConfigdDetached(String),
    /// `pluginctl -c <hook>`, run directly (configd has no generic action for it).
    Pluginctl(&'static str),
    /// `ferrowall configure <step>` (port/files/ferrowall-configure.php).
    Configure(&'static str),
    /// A state file the stock pages and OPNsense's scripts read, written as `file_safe()`
    /// writes one (a temporary file beside it, its mode set, renamed over it).
    File {
        path: std::path::PathBuf,
        contents: String,
        mode: u32,
    },
    /// A state file removed (`@unlink()`): one already gone is the wanted state.
    Remove(std::path::PathBuf),
}

impl Step {
    pub fn configd(action: &str, params: &[&str]) -> Step {
        let event = configdp(action, params);
        Step {
            name: event.clone(),
            run: StepKind::Configd(event),
        }
    }

    /// `configd_run($event, true)`: the event as written, not waited for.
    pub fn detached(event: &str) -> Step {
        let event = event.to_string();
        Step {
            name: event.clone(),
            run: StepKind::ConfigdDetached(event),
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

    pub fn file(path: std::path::PathBuf, contents: String, mode: u32) -> Step {
        Step {
            name: format!("write {}", path.display()),
            run: StepKind::File {
                path,
                contents,
                mode,
            },
        }
    }

    pub fn remove(path: std::path::PathBuf) -> Step {
        Step {
            name: format!("remove {}", path.display()),
            run: StepKind::Remove(path),
        }
    }
}

/// A legacy page: its GET (the page's data) and its POST (the save).
pub struct Page {
    /// The page's file, `system_general.php`.
    pub name: &'static str,
    pub get: fn(&Visit) -> Result<Value, Error>,
    pub post: fn(&mut Visit, &Value) -> Saved,
    /// The configd actions a save validates against, asked before the config is locked so
    /// a slow configd holds up no other writer.
    pub prefetch: &'static [&'static str],
    /// A POST that only reads (it answers from the network, say): the config is not locked,
    /// nothing is written or run, and its answer is sent as it is.
    pub reads: bool,
}

/// Every legacy page ferrowall answers.
pub fn pages() -> &'static [Page] {
    &[
        super::system_general::PAGE,
        super::system_advanced_admin::PAGE,
        super::system_advanced_misc::PAGE,
        super::crash_reporter::PAGE,
        super::system_authservers::PAGE,
        super::services_opendns::PAGE,
        super::services_ntpd::PAGE,
        super::services_ntpd_gps::PAGE,
        super::services_ntpd_pps::PAGE,
        super::system_authservers::PICKER,
        super::diag_authentication::PAGE,
        super::diag_backup::PAGE,
        super::interfaces::PAGE,
        super::interfaces_ppps::PAGE,
        super::interfaces_ppps_edit::PAGE,
        super::status_wireless::PAGE,
        super::firewall_scrub::PAGE,
        super::firewall_scrub_edit::PAGE,
        super::firewall_schedule::PAGE,
        super::firewall_schedule_edit::PAGE,
        super::system_advanced_firewall::PAGE,
        super::system_usermanager_passwordmg::PAGE,
    ]
}

pub fn page(name: &str) -> Option<&'static Page> {
    pages().iter().find(|page| page.name == name)
}

/// Who asked: the request's `Host` and `User-Agent`, its query string, and its address.
#[derive(Debug, Clone, Copy, Default)]
pub struct Client<'a> {
    pub host: &'a str,
    pub user_agent: Option<&'a str>,
    /// The query string, without the `?`.
    pub query: &'a str,
    /// `$_SERVER['REMOTE_ADDR']`.
    pub remote: Option<std::net::IpAddr>,
    /// The signed-in user (`$_SESSION['Username']`).
    pub user: &'a str,
    /// The session's `user_shouldChangePassword`.
    pub should_change_password: bool,
}

/// The page's GET, read from the current config.
pub fn get(
    state: &AppState,
    page: &Page,
    catalog: &Catalog,
    client: Client,
) -> Result<Value, Error> {
    let mut doc = Config::open(&state.config_path)?.document;
    let visit = Visit {
        state,
        doc: &mut doc,
        catalog,
        host: client.host,
        user_agent: client.user_agent,
        revision: ferrowall_model::Revision::default(),
        user: client.user,
        query: crate::mvc::request::parse_input(client.query),
        remote: client.remote,
        should_change_password: client.should_change_password,
        prefetched: HashMap::new(),
        failure: RefCell::new(None),
    };
    let answer = (page.get)(&visit);
    match visit.failed() {
        Some(err) => Err(err),
        None => answer,
    }
}

/// The page's POST: validated against the locked config, written, then its steps run.
pub fn post(
    state: &AppState,
    page: &Page,
    user: &str,
    catalog: &Catalog,
    posted: &Value,
    revision: &ferrowall_model::Revision,
    client: Client,
) -> Result<Value, Error> {
    if page.reads {
        return read_post(state, page, catalog, posted, revision, client);
    }
    // A page whose script changed since the verified version saves nothing: refused before
    // anything is checked, written or run.
    let name = page.name.strip_suffix(".php").unwrap_or(page.name);
    if let Some(refused) = crate::guard::refusal(state, crate::guard::pages::Target::Legacy(name)) {
        return Ok(json!({"result": "failed", "input_errors": [refused]}));
    }
    let mut prefetched = HashMap::new();
    for event in page.prefetch {
        use ferrowall_model::Backend;
        prefetched.insert((*event).to_string(), state.configd.configd_run(event)?);
    }
    let mut config = Config::open(&state.config_path)?;
    config.lock()?;
    let mut doc = config.document.clone();
    let mut visit = Visit {
        state,
        doc: &mut doc,
        catalog,
        host: client.host,
        user_agent: client.user_agent,
        revision: revision.clone(),
        user,
        query: crate::mvc::request::parse_input(client.query),
        remote: client.remote,
        should_change_password: client.should_change_password,
        prefetched,
        failure: RefCell::new(None),
    };
    let saved = (page.post)(&mut visit, posted);
    if let Some(err) = visit.failed() {
        config.unlock()?;
        return Err(err);
    }
    let writes = matches!(
        saved,
        Saved::Done { .. } | Saved::Page { write: Some(_), .. } | Saved::Custom(_)
    );
    // write_config() refuses a user with `user-config-readonly`; the save is refused here
    // outright, nothing written or run.
    if writes
        && user != "root"
        && state.acl().has_privilege(
            &config.document,
            user,
            "user-config-readonly",
            client.remote,
        )
    {
        config.unlock()?;
        let refused = format!("User {user} denied for write access (user-config-readonly set)");
        return Ok(json!({"result": "failed", "input_errors": [refused]}));
    }
    match saved {
        Saved::Invalid(errors) => {
            config.unlock()?;
            Ok(json!({"result": "failed", "input_errors": errors}))
        }
        Saved::Custom(work) => {
            let answer = work(&mut config, state, revision);
            if config.is_locked() {
                config.unlock()?;
            }
            answer
        }
        Saved::Page {
            answer,
            write,
            steps,
        } => page_saved(state, &mut config, doc, revision, (answer, write, steps)),
        Saved::Done {
            message,
            args,
            steps,
            extra,
        } => {
            let language = crate::base::controller_root::language(&doc, Some(user));
            regroup(&mut doc.root);
            config.document = doc;
            config.save(revision)?;
            let catalog = state.catalog(&language);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let message = ferrowall_model::sprintf(catalog.gettext(message), &args);
            let failed: Vec<String> = steps
                .iter()
                .filter(|step| !run(state, step))
                .map(|step| step.name.clone())
                .collect();
            let mut answer = json!({"result": "saved", "savemsg": message, "failed_steps": failed});
            if let Value::Object(fields) = &mut answer {
                fields.extend(extra);
            }
            Ok(answer)
        }
    }
}

/// [`Saved::Page`]: the document written when the page wrote it, then its steps.
fn page_saved(
    state: &AppState,
    config: &mut Config,
    mut doc: Document,
    revision: &ferrowall_model::Revision,
    (mut answer, write, steps): (Value, Option<Write>, Vec<Step>),
) -> Result<Value, Error> {
    if let Some(write) = write {
        regroup(&mut doc.root);
        config.document = doc;
        let mut revision = revision.clone();
        if let Write::Described(description) = write {
            revision.description = Some(description);
        }
        config.save(&revision)?;
    } else {
        config.unlock()?;
    }
    let failed: Vec<String> = steps
        .iter()
        .filter(|step| !run(state, step))
        .map(|step| step.name.clone())
        .collect();
    answer["failed_steps"] = json!(failed);
    Ok(answer)
}

/// A reading POST: the page's handler on the current config, unlocked; only its answer counts.
fn read_post(
    state: &AppState,
    page: &Page,
    catalog: &Catalog,
    posted: &Value,
    revision: &ferrowall_model::Revision,
    client: Client,
) -> Result<Value, Error> {
    let mut doc = Config::open(&state.config_path)?.document;
    let mut visit = Visit {
        state,
        doc: &mut doc,
        catalog,
        host: client.host,
        user_agent: client.user_agent,
        revision: revision.clone(),
        user: "",
        query: crate::mvc::request::parse_input(client.query),
        remote: client.remote,
        should_change_password: client.should_change_password,
        prefetched: HashMap::new(),
        failure: RefCell::new(None),
    };
    let saved = (page.post)(&mut visit, posted);
    if let Some(err) = visit.failed() {
        return Err(err);
    }
    Ok(match saved {
        Saved::Page { answer, .. } => answer,
        Saved::Invalid(errors) => json!({"result": "failed", "input_errors": errors}),
        Saved::Done { .. } | Saved::Custom(_) => Value::Null,
    })
}

/// One step; `false` when it failed.
fn run(state: &AppState, step: &Step) -> bool {
    use ferrowall_model::Backend;
    match &step.run {
        StepKind::Configd(event) => state.configd.configd_run(event).is_ok(),
        StepKind::ConfigdDetached(event) => state.configd.run_detached(event).is_ok(),
        StepKind::Configure(name) => state.configd.configure(name).is_ok(),
        StepKind::Pluginctl(hook) => pluginctl(&state.pluginctl, hook),
        StepKind::File {
            path,
            contents,
            mode,
        } => file_safe(path, contents, *mode).is_ok(),
        StepKind::Remove(path) => match std::fs::remove_file(path) {
            Ok(()) => true,
            Err(err) => err.kind() == std::io::ErrorKind::NotFound,
        },
    }
}

/// `file_safe($file, $text, $mode)` (util.inc), the temporary file made with its mode, so
/// a file that holds secrets is never readable to others on the way. As `tempnam()` does,
/// the temporary name is random and made exclusively: a file or symlink someone left at a
/// name is never written through, and two saves at once never share one.
fn file_safe(path: &Path, contents: &str, mode: u32) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let (temp, mut file) = loop {
        let mut unique = [0u8; 8];
        getrandom::fill(&mut unique).map_err(|err| std::io::Error::other(err.to_string()))?;
        let suffix: String = unique.iter().map(|byte| format!("{byte:02x}")).collect();
        let temp = path.with_file_name(format!(".{name}-{suffix}"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&temp)
        {
            Ok(file) => break (temp, file),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
    };
    file.write_all(contents.as_bytes())?;
    // `mode()` is masked by the umask; the file's mode is set as given, as chmod() does.
    file.set_permissions(std::fs::Permissions::from_mode(mode))?;
    std::fs::rename(&temp, path)
}

fn pluginctl(program: &Path, hook: &str) -> bool {
    Command::new(program)
        .args(["-c", hook])
        .status()
        .is_ok_and(|status| status.success())
}

/// What `write_config()` does to the whole config, writing it from PHP's array: repeated
/// elements, one list in the array, come out together at the first one's place.
pub(super) fn regroup(element: &mut Element) {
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
    pub host: &'a str,
    pub user_agent: Option<&'a str>,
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
    let client = Client {
        host: request.host,
        user_agent: request.user_agent,
        query: request.uri.split_once('?').map_or("", |(_, query)| query),
        remote: Some(request.remote),
        user: &user,
        should_change_password: session.flag("user_shouldChangePassword"),
    };
    let answered = if *request.method == hyper::Method::GET {
        get(state, page, &catalog, client)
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
        let answer = post(state, page, &user, &catalog, &posted, &revision, client);
        // The Password page's save of a new password ends the session's forced change.
        if let Ok(saved) = &answer {
            if saved["result"] == "saved" && saved["password_changed"] == true {
                session.remove("user_shouldChangePassword");
                let _ = state.sessions.save(session);
            }
        }
        answer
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_file_is_never_written_through_a_planted_temporary_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".interfaces.apply");
        let victim = dir.path().join("victim");
        std::fs::write(&victim, "kept").unwrap();
        // Where a predictable temporary name would be, a symlink a local user left.
        let planted = dir
            .path()
            .join(format!("..interfaces.apply-{}", std::process::id()));
        std::os::unix::fs::symlink(&victim, &planted).unwrap();
        file_safe(&path, "secret", 0o600).unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "kept");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "secret");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
