//! `ApiMutableServiceControllerBase`: `status`, `start`, `stop`, `restart`
//! and the default `reconfigure`, with the per-service overrides of the
//! controllers in this menu section.

use serde_json::{json, Value};

use super::mvc::Session;
use crate::App;

/// How `serviceEnabled()` is answered.
#[derive(Clone, Copy)]
pub enum Enabled {
    /// `(string)$model->getNodeByReference($path) == '1'`.
    Path(&'static str),
    /// Radvd: "consider this always on".
    Always,
    /// Kea: DHCPv4 or DHCPv6 enabled.
    Kea,
    /// Captive portal `isEnabled()`: any enabled zone.
    AnyZone,
}

#[derive(Clone, Copy)]
pub struct Service {
    pub name: &'static str,
    pub model: &'static str,
    pub enabled: Enabled,
    pub template: Option<&'static str>,
    pub force_restart: bool,
    pub firewall_reload: bool,
}

/// The service controllers that extend `ApiMutableServiceControllerBase`, by API module.
pub fn service(module: &str) -> Option<Service> {
    let (name, model, enabled, template, force_restart, firewall_reload) = match module {
        "unbound" => ("unbound", "OPNsense/Unbound/Unbound.xml", Enabled::Path("general.enabled"), None, true, false),
        "dnsmasq" => ("dnsmasq", "OPNsense/Dnsmasq/Dnsmasq.xml", Enabled::Path("enable"), None, true, true),
        "kea" => ("kea", "OPNsense/Kea/KeaDhcpv4.xml", Enabled::Kea, Some("OPNsense/Kea"), true, false),
        "monit" => ("monit", "OPNsense/Monit/Monit.xml", Enabled::Path("general.enabled"), Some("OPNsense/Monit"), false, false),
        "ids" => ("ids", "OPNsense/IDS/IDS.xml", Enabled::Path("general.enabled"), Some("OPNsense/IDS"), true, false),
        "radvd" => ("radvd", "OPNsense/Radvd/Radvd.xml", Enabled::Always, Some("OPNsense/Radvd"), true, false),
        "captiveportal" => (
            "captiveportal",
            "OPNsense/CaptivePortal/CaptivePortal.xml",
            Enabled::AnyZone,
            Some("OPNsense/Captiveportal"),
            true,
            true,
        ),
        _ => return None,
    };
    Some(Service { name, model, enabled, template, force_restart, firewall_reload })
}

pub async fn run(app: &App, event: &str) -> String {
    crate::configd::run(&app.inner.configd_socket, event).await.unwrap_or_else(|message| message)
}

impl Service {
    fn command(&self, verb: &str) -> String {
        format!("'{}' {verb}", self.name)
    }

    pub fn enabled(&self, app: &App) -> bool {
        match self.enabled {
            Enabled::Always => true,
            Enabled::Path(path) => Session::open(app, self.model).map(|session| session.value(path) == "1").unwrap_or(false),
            Enabled::Kea => ["OPNsense/Kea/KeaDhcpv4.xml", "OPNsense/Kea/KeaDhcpv6.xml"]
                .iter()
                .any(|model| Session::open(app, model).map(|session| session.value("general.enabled") == "1").unwrap_or(false)),
            Enabled::AnyZone => Session::open(app, self.model)
                .map(|session| session.items("zones.zone").iter().any(|zone| {
                    zone.children.iter().any(|(name, value)| name == "enabled" && *value == opn_model::NodeValue::Leaf("1".into()))
                }))
                .unwrap_or(false),
        }
    }

    pub async fn status(&self, app: &App) -> Value {
        let response = run(app, &self.command("status")).await;
        let found = |needle: &str| response.find(needle).is_some_and(|at| at > 0);
        let status = if found("not running") {
            if self.enabled(app) { "stopped" } else { "disabled" }
        } else if found("is running") {
            "running"
        } else if !self.enabled(app) {
            "disabled"
        } else {
            "unknown"
        };
        json!({"status": status, "widget": {"caption_restart": "Restart", "caption_start": "Start", "caption_stop": "Stop"}})
    }

    /// `start|stop|restart`: POST runs the action, GET answers an empty response.
    pub async fn action(&self, app: &App, is_get: bool, verb: &str) -> Value {
        if is_get {
            return json!({"response": []});
        }
        json!({"response": run(app, &self.command(verb)).await.trim()})
    }

    /// The base `reconfigureAction()`.
    pub async fn reconfigure(&self, app: &App, is_get: bool) -> Value {
        if is_get {
            return json!({"status": "failed"});
        }
        let enabled = self.enabled(app);
        if self.force_restart || !enabled {
            run(app, &self.command("stop")).await;
        }
        if self.firewall_reload {
            run(app, "filter reload skip_alias").await;
        }
        if let Some(template) = self.template {
            let result = run(app, &format!("template reload {template}")).await;
            if result.trim() != "OK" {
                return json!({
                    "errorMessage": format!("Template generation failed for internal service \"{}\". See backend log for details.", self.name),
                    "errorTitle": "Configuration exception",
                });
            }
        }
        if enabled {
            if self.force_restart || self.status(app).await["status"] != "running" {
                run(app, &self.command("start")).await;
            } else {
                run(app, &self.command("reload")).await;
            }
        }
        json!({"status": "ok"})
    }
}
