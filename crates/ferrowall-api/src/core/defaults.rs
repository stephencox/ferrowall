//! `controllers/OPNsense/Core/Api/DefaultsController.php`: System: Configuration:
//! Defaults. The LAN address the factory config gives, the config's sections as
//! `ConfigMaintenance` finds them, a reset of the sections chosen, and the factory reset
//! (configd's, detached, so the answer reaches the browser first).

use ferrowall_model::config_maintenance::ConfigMaintenance;
use ferrowall_model::{Config, Document};
use hyper::Method;
use serde_json::{json, Value};

use crate::base::api_mutable_model_controller_base::{with_context, Failure, ModelController};
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::AppState;

pub fn routes(api: &mut Endpoints) {
    api.route("core", "defaults", "get", |call| Box::pin(get(call)));
    api.route("core", "defaults", "get_installed_sections", |call| {
        Box::pin(installed_sections(call))
    });
    api.route("core", "defaults", "reset", |call| Box::pin(reset(call)));
    api.route("core", "defaults", "factory_defaults", |call| {
        Box::pin(factory_defaults(call))
    });
}

/// `throwReadOnly()`.
pub(super) fn throw_read_only(state: &AppState, call: &Call) -> Result<(), Failure> {
    let user = call.user.as_ref().map_or("", |user| user.name.as_str());
    let doc = Config::open(&state.config_path)?.document;
    if state
        .acl()
        .has_privilege(&doc, user, "user-config-readonly", Some(call.remote))
    {
        return Err(Failure::User {
            message: ferrowall_model::sprintf(
                call.catalog
                    .gettext("User %s denied for write access (user-config-readonly set)"),
                &[user],
            ),
            title: call.catalog.gettext("General access").into(),
        });
    }
    Ok(())
}

/// `getAction()`: the factory config's LAN address, else `192.168.1.1`.
async fn get(call: Call) -> Reply {
    ModelController::run(call, |state, _| {
        let found = std::fs::read_to_string(&state.config_default)
            .ok()
            .and_then(|text| Document::parse(&text).ok())
            .and_then(|doc| {
                let address = doc
                    .root
                    .child("interfaces")?
                    .child("lan")?
                    .child("ipaddr")?
                    .text();
                (!crate::php::empty_text(&address)).then_some(address)
            });
        Ok(json!({ "default_ip": found.unwrap_or_else(|| "192.168.1.1".into()) }))
    })
    .await
}

fn maintenance(state: &AppState) -> ConfigMaintenance {
    ConfigMaintenance::load(&state.app_dir.join("models"))
}

/// `getInstalledSectionsAction()`: the sections, by their translated description
/// (`strcasecmp`).
async fn installed_sections(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        let mut items: Vec<(String, Value)> = maintenance(state)
            .traverse(&doc)
            .into_iter()
            .map(|section| {
                let description = call.catalog.gettext(&section.description).to_string();
                let item = json!({
                    "description": description,
                    "installed": if section.installed { "1" } else { "0" },
                    "id": section.id,
                });
                (description.to_ascii_lowercase(), item)
            })
            .collect();
        items.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(json!({ "items": items.into_iter().map(|(_, item)| item).collect::<Vec<_>>() }))
    })
    .await
}

/// `resetAction()`: each section posted reset (a model to its defaults, any other removed),
/// then the config saved once, under the config lock.
async fn reset(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        throw_read_only(state, call)?;
        let items: Vec<String> = match call.post.get("items") {
            Some(Value::Array(items)) if call.method == Method::POST && !items.is_empty() => {
                items.iter().map(crate::php::string).collect()
            }
            Some(Value::Object(items)) if call.method == Method::POST && !items.is_empty() => {
                items.values().map(crate::php::string).collect()
            }
            _ => return Ok(json!({ "status": "failed" })),
        };
        let mut config = Config::open(&state.config_path)?;
        config.lock()?;
        let maintenance = maintenance(state);
        let current = config.document.clone();
        with_context(state, &current, &call.catalog, |ctx| {
            items
                .iter()
                .try_for_each(|section| maintenance.reset(&mut config.document, section, ctx))
        })?;
        config.save(&call.revision(None))?;
        Ok(json!({ "status": "ok" }))
    })
    .await
}

/// `factoryDefaultsAction()`: `system reset_factory_defaults`, detached.
async fn factory_defaults(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        throw_read_only(state, call)?;
        if call.method != Method::POST {
            return Ok(json!({ "status": "failed" }));
        }
        state
            .configd
            .run_detached("system reset_factory_defaults")?;
        Ok(json!({ "status": "ok" }))
    })
    .await
}
