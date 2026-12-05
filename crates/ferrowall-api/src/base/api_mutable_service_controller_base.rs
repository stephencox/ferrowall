//! `controllers/OPNsense/Base/ApiMutableServiceControllerBase.php`: start, stop, restart,
//! status and reconfigure of one service, with the service named for configd as
//! `escapeshellarg($internalServiceName)`.

use ferrowall_model::{sprintf, Backend, Config, Error};
use hyper::Method;
use serde_json::json;

use super::api_mutable_model_controller_base::{with_context, Failure, ModelController, Outcome};
use crate::backend::{configdp, escapeshellarg};
use crate::mvc::router::{Call, Reply};
use crate::AppState;

/// A service controller's statics, and the hooks it overrides.
#[derive(Debug, Clone, Copy)]
pub struct MutableServiceController {
    /// `$internalServiceName`.
    pub service: &'static str,
    /// `$internalServiceClass`.
    pub model: ModelController,
    /// `serviceEnabled()`: by default `$internalServiceEnabled`, the model field that is `1`
    /// when the service is enabled.
    pub enabled: Enabled,
    /// `$internalServiceTemplate`.
    pub template: Option<&'static str>,
    /// `reconfigureForceRestart()`.
    pub force_restart: bool,
    /// `invokeInterfaceRegistration()`.
    pub interface_registration: bool,
    /// `invokeFirewallReload()`.
    pub firewall_reload: bool,
}

/// How a service controller's `serviceEnabled()` answers.
#[derive(Debug, Clone, Copy)]
pub enum Enabled {
    /// The base's own: this field of the stored model reads `1`.
    Field(&'static str),
    /// A controller that overrides it to `true` (Radvd's).
    Always,
    /// A controller's own check over the stored config (Kea's: DHCPv4 or DHCPv6 on).
    Own(fn(&AppState, &Call) -> Result<bool, Error>),
}

impl MutableServiceController {
    pub(crate) fn command(&self, verb: &str) -> String {
        format!("{} {verb}", escapeshellarg(self.service))
    }

    /// `serviceEnabled()`: the enabled field of the stored model reads `1` as a string (its
    /// `__toString()`: a `LegacyLinkField` reads its source, IPsec's `<ipsec><enable>`).
    fn is_enabled(&self, state: &AppState, call: &Call) -> Result<bool, Error> {
        let field = match self.enabled {
            Enabled::Field(field) => field,
            Enabled::Always => return Ok(true),
            Enabled::Own(check) => return check(state, call),
        };
        let doc = Config::open(&state.config_path)?.document;
        with_context(state, &doc, &call.catalog, |ctx| {
            let model = self.model.load(state, ctx)?;
            Ok(model
                .get_node_by_reference(field)
                .is_some_and(|node| node.display() == "1"))
        })
    }

    /// `statusAction()`'s status.
    pub(crate) fn status_of(&self, state: &AppState, call: &Call) -> Result<&'static str, Error> {
        let response = state
            .configd
            .configd_run(&self.command("status"))
            .unwrap_or_default();
        // strpos() > 0: a match at the very start doesn't count.
        let found = |needle: &str| response.find(needle).is_some_and(|at| at > 0);
        Ok(if found("not running") {
            if self.is_enabled(state, call)? {
                "stopped"
            } else {
                "disabled"
            }
        } else if found("is running") {
            "running"
        } else if !self.is_enabled(state, call)? {
            "disabled"
        } else {
            "unknown"
        })
    }

    pub(crate) fn reconfigure_now(&self, state: &AppState, call: &Call) -> Outcome {
        if call.method != Method::POST {
            return Ok(json!({"status": "failed"}));
        }
        let configd = &state.configd;
        let enabled = self.is_enabled(state, call)?;
        let run = |verb: &str| {
            configd
                .configd_run(&self.command(verb))
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        let (mut verb, mut result) = ("stop", "OK".to_string());
        if self.force_restart || !enabled {
            result = run("stop");
        }
        if self.interface_registration {
            super::api_controller_base::run_interface_registration(state);
        }
        if self.firewall_reload {
            let _ = configd.configd_run("filter reload skip_alias");
        }
        if let Some(template) = self.template {
            let result = configd
                .configd_run(&configdp("template reload", &[template]))
                .unwrap_or_default();
            if result.trim() != "OK" {
                let catalog = &call.catalog;
                return Err(Failure::User {
                    message: sprintf(
                        catalog.gettext("Template generation failed for internal service \"%s\". See backend log for details."),
                        &[self.service],
                    ),
                    title: catalog.gettext("Configuration exception").to_string(),
                });
            }
        }
        if enabled {
            verb = if self.force_restart || self.status_of(state, call)? != "running" {
                "start"
            } else {
                "reload"
            };
            result = run(verb);
        }
        if result != "OK" {
            let message = sprintf(
                call.catalog.gettext("Service \"%s\" failed to %s."),
                &[self.service, verb],
            );
            return Ok(json!({"status": "failed", "status_msg": message}));
        }
        Ok(json!({"status": "ok"}))
    }

    /// `startAction()`, `stopAction()`, `restartAction()`: on a POST, configd's trimmed answer.
    async fn verb(self, call: Call, verb: &'static str) -> Reply {
        ModelController::run(call, move |state, call| {
            if call.method != Method::POST {
                return Ok(json!({"response": []}));
            }
            let response = state
                .configd
                .configd_run(&self.command(verb))
                .unwrap_or_default();
            Ok(json!({"response": response.trim()}))
        })
        .await
    }

    pub async fn start(self, call: Call) -> Reply {
        self.verb(call, "start").await
    }

    pub async fn stop(self, call: Call) -> Reply {
        self.verb(call, "stop").await
    }

    pub async fn restart(self, call: Call) -> Reply {
        self.verb(call, "restart").await
    }

    /// `reconfigureAction()`: on a POST, stopped first when forced or disabled, the interfaces
    /// registered, the filter and the template reloaded when the controller asks, then
    /// started, or reloaded when it already runs and no restart is forced; `failed` with a
    /// message when the last stop, start or reload didn't answer `OK`.
    pub async fn reconfigure(self, call: Call) -> Reply {
        ModelController::run(call, move |state, call| self.reconfigure_now(state, call)).await
    }

    /// `statusAction()`: running, stopped, disabled or unknown, with the widget's captions.
    pub async fn status(self, call: Call) -> Reply {
        ModelController::run(call, move |state, call| {
            let catalog = &call.catalog;
            Ok(json!({
                "status": self.status_of(state, call)?,
                "widget": {
                    "caption_restart": catalog.gettext("Restart"),
                    "caption_start": catalog.gettext("Start"),
                    "caption_stop": catalog.gettext("Stop"),
                },
            }))
        })
        .await
    }
}
