//! The firmware controller's other actions: a changelog, the update log, a package's license
//! and details, whether an action is running and how far it got, and the actions themselves,
//! started detached as PHP starts them (`configdRun($action, true)`), answering their job id.

use hyper::Method;
use serde_json::{json, Value};

use super::{answer, audit, param, user_name};
use crate::backend::configdp;
use crate::mvc::router::{Call, Endpoints, Reply};

pub(super) fn routes(api: &mut Endpoints) {
    api.route("core", "firmware", "changelog", |call| {
        Box::pin(changelog(call))
    });
    api.route("core", "firmware", "log", |call| Box::pin(log(call)));
    api.route("core", "firmware", "license", |call| {
        Box::pin(text(call, "license"))
    });
    api.route("core", "firmware", "details", |call| {
        Box::pin(text(call, "details"))
    });
    api.route("core", "firmware", "running", |call| {
        Box::pin(running(call))
    });
    api.route("core", "firmware", "upgradestatus", |call| {
        Box::pin(upgradestatus(call))
    });
    api.route("core", "firmware", "check", |call| {
        Box::pin(start(call, Start::new("firmware check").uuid_first()))
    });
    api.route("core", "firmware", "reboot", |call| {
        Box::pin(start(
            call,
            Start::new("firmware reboot").audit("executed a reboot"),
        ))
    });
    api.route("core", "firmware", "poweroff", |call| {
        Box::pin(start(
            call,
            Start::new("firmware poweroff").audit("executed a poweroff"),
        ))
    });
    api.route("core", "firmware", "update", |call| {
        Box::pin(start(
            call,
            Start::new("firmware update")
                .audit("executed a firmware update")
                .flushed()
                .uuid_first(),
        ))
    });
    api.route("core", "firmware", "upgrade", |call| {
        Box::pin(start(
            call,
            Start::new("firmware upgrade")
                .audit("executed a firmware upgrade")
                .flushed()
                .uuid_first(),
        ))
    });
    api.route("core", "firmware", "cleanup", |call| {
        Box::pin(start(call, Start::new("firmware cleanup")))
    });
    api.route("core", "firmware", "connection", |call| {
        Box::pin(start(call, Start::new("firmware connection")))
    });
    api.route("core", "firmware", "health", |call| {
        Box::pin(start(call, Start::new("firmware health")))
    });
    api.route("core", "firmware", "audit", |call| {
        Box::pin(start(
            call,
            Start::new("firmware audit").audit("executed a security audit"),
        ))
    });
    api.route("core", "firmware", "reinstall", |call| {
        Box::pin(package(
            call,
            "reinstall",
            "executed a reinstall of package",
        ))
    });
    api.route("core", "firmware", "install", |call| {
        Box::pin(package(call, "install", "executed an install of package"))
    });
    api.route("core", "firmware", "remove", |call| {
        // As PHP words it.
        Box::pin(package(call, "remove", "executed an remove of package"))
    });
    api.route("core", "firmware", "lock", |call| {
        Box::pin(lock(call, "lock", "locked package"))
    });
    api.route("core", "firmware", "unlock", |call| {
        Box::pin(lock(call, "unlock", "unlocked package"))
    });
    api.route("core", "firmware", "sync_plugins", |call| {
        Box::pin(sync(call, "firmware sync", Some("executed a plugins sync")))
    });
    api.route("core", "firmware", "resync_plugins", |call| {
        Box::pin(sync(call, "firmware resync", None))
    });
}

fn failure() -> Reply {
    answer(json!({"status": "failure"}))
}

/// `SanitizeFilter`'s `version`: letters, digits and dots.
fn version_filter(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.')
        .collect()
}

/// `SanitizeFilter`'s `pkgname`: letters, digits, `.`, `_` and `-`.
fn pkgname(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect()
}

async fn run(call: &Call, event: &str) -> String {
    call.state
        .configd
        .run_async(event)
        .await
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// `trim($backend->configdRun($event, true))`: the job id of the action started.
async fn detached(call: &Call, event: &str) -> String {
    let configd = call.state.configd.clone();
    let event = event.to_string();
    tokio::task::spawn_blocking(move || configd.run_detached(&event))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn log_user(call: &Call, what: &str) {
    audit(&format!("[Firmware] User {} {what}", user_name(call)));
}

async fn changelog(call: Call) -> Reply {
    if call.method != Method::POST {
        return failure();
    }
    let version = version_filter(&param(&call, 0));
    let html = run(&call, &configdp("firmware changelog html", &[&version])).await;
    let date = run(&call, &configdp("firmware changelog date", &[&version])).await;
    if crate::php::empty(Some(&json!(html))) {
        return failure();
    }
    answer(json!({"status": "ok", "version": version, "html": html, "date": date}))
}

async fn log(call: Call) -> Reply {
    if call.method != Method::POST {
        return failure();
    }
    let clear = !crate::php::empty(Some(&json!(param(&call, 0))));
    let text = run(
        &call,
        if clear {
            "firmware log clear"
        } else {
            "firmware log show"
        },
    )
    .await;
    let mut response = json!({"status": "ok"});
    if !crate::php::empty(Some(&json!(text))) {
        response["log"] = json!(text);
    }
    answer(response)
}

/// `licenseAction()` and `detailsAction()`: the package's text under `key`, or nothing. The
/// name goes into the action unquoted, as PHP's `sprintf()` puts it.
async fn text(call: Call, key: &'static str) -> Reply {
    if call.method != Method::POST {
        return answer(json!([]));
    }
    let package = pkgname(&param(&call, 0));
    let text = run(&call, &format!("firmware {key} {package}")).await;
    if crate::php::empty(Some(&json!(text))) {
        return answer(json!([]));
    }
    answer(json!({ key: text }))
}

async fn running(call: Call) -> Reply {
    answer(json!({"status": run(&call, "firmware running").await}))
}

async fn upgradestatus(call: Call) -> Reply {
    let log = run(&call, "firmware status").await;
    let status = if log.is_empty() {
        "error"
    } else if log.contains("***DONE***") {
        "done"
    } else if log.contains("***REBOOT***") {
        "reboot"
    } else {
        "running"
    };
    answer(json!({"status": status, "log": log}))
}

/// A detached action as its PHP action starts it.
struct Start {
    event: &'static str,
    audit: Option<&'static str>,
    /// `firmware flush` first, waited for.
    flush: bool,
    /// The answer's keys in the order `msg_uuid`, `status`.
    uuid_first: bool,
}

impl Start {
    fn new(event: &'static str) -> Start {
        Start {
            event,
            audit: None,
            flush: false,
            uuid_first: false,
        }
    }

    fn audit(mut self, what: &'static str) -> Start {
        self.audit = Some(what);
        self
    }

    fn flushed(mut self) -> Start {
        self.flush = true;
        self
    }

    fn uuid_first(mut self) -> Start {
        self.uuid_first = true;
        self
    }
}

fn started(uuid: String, uuid_first: bool) -> Reply {
    answer(if uuid_first {
        json!({"msg_uuid": uuid, "status": "ok"})
    } else {
        json!({"status": "ok", "msg_uuid": uuid})
    })
}

async fn start(call: Call, start: Start) -> Reply {
    if call.method != Method::POST {
        return failure();
    }
    if let Some(what) = start.audit {
        log_user(&call, what);
    }
    if start.flush {
        let _ = call.state.configd.run_async("firmware flush").await;
    }
    let uuid = detached(&call, start.event).await;
    started(uuid, start.uuid_first)
}

/// `reinstallAction()`, `installAction()` and `removeAction()`: the package's action with
/// its name sanitized and quoted.
async fn package(call: Call, action: &'static str, what: &'static str) -> Reply {
    if call.method != Method::POST {
        return failure();
    }
    let given = param(&call, 0);
    log_user(&call, &format!("{what} {given}"));
    let name = pkgname(&given);
    let uuid = detached(&call, &configdp(&format!("firmware {action}"), &[&name])).await;
    started(uuid, false)
}

/// `lockAction()` and `unlockAction()`: as a package action, refused when the sanitized
/// name is empty.
async fn lock(call: Call, action: &'static str, what: &'static str) -> Reply {
    if call.method != Method::POST {
        return failure();
    }
    let given = param(&call, 0);
    log_user(&call, &format!("{what} {given}"));
    let name = pkgname(&given);
    if crate::php::empty(Some(&json!(name))) {
        return failure();
    }
    let uuid = detached(&call, &configdp(&format!("firmware {action}"), &[&name])).await;
    started(uuid, true)
}

/// `syncPluginsAction()` and `resyncPluginsAction()`: the action's answer, lower case.
async fn sync(call: Call, event: &'static str, what: Option<&'static str>) -> Reply {
    if call.method != Method::POST {
        return failure();
    }
    if let Some(what) = what {
        log_user(&call, what);
    }
    let status = run(&call, event).await.to_lowercase();
    answer(json!({ "status": Value::String(status) }))
}
