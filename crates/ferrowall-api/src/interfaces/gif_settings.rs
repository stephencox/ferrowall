//! `controllers/OPNsense/Interfaces/Api/GifSettingsController.php`: GIF tunnels, and the
//! tunnel controller GRE's twin shares (`GreSettingsController.php` is the same with its own
//! names).
//!
//! A new tunnel takes the first free `<kind><N>` and keeps it when set; each save leaves the
//! device in `/tmp/.<kind>.todo` (0750) for `interface <kind> configure`. A tunnel assigned
//! as an interface can't be deleted. `get_if_options` lists where a tunnel may start.

use std::future::Future;
use std::pin::Pin;

use ferrowall_model::Backend;
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::{assigned_as, first_free, param, stash, stored};
use crate::base::api_mutable_model_controller_base::{
    failed, Edit, Failure, ModelController, Outcome, Saving,
};
use crate::mvc::router::{Call, Endpoints, Reply};

/// One kind of tunnel: its model, its names, and its messages.
#[derive(Clone, Copy)]
pub(super) struct Tunnel {
    pub model: ModelController,
    /// The model's array and post field, `gif` or `gre`.
    pub kind: &'static str,
    /// `gifif` or `greif`.
    pub device: &'static str,
    pub in_use: &'static str,
    pub in_use_title: &'static str,
    pub configure: &'static str,
}

const GIF: Tunnel = Tunnel {
    model: ModelController {
        class: r"OPNsense\Interfaces\Gif",
        name: "gif",
        save_requires_admin: false,
    },
    kind: "gif",
    device: "gifif",
    in_use: "Cannot delete GIF. Currently in use by [%s] %s",
    in_use_title: "GIF in use",
    configure: "interface gif configure",
};

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("interfaces", "gif_settings", "get", |call| {
        Box::pin(GIF.model.get(call))
    });
    api.route("interfaces", "gif_settings", "set", |call| {
        Box::pin(GIF.model.set(call))
    });
    api.route("interfaces", "gif_settings", "search_item", |call| {
        GIF.search(call)
    });
    api.route("interfaces", "gif_settings", "get_item", |call| {
        GIF.get(call)
    });
    api.route("interfaces", "gif_settings", "add_item", |call| {
        GIF.add(call)
    });
    api.route("interfaces", "gif_settings", "set_item", |call| {
        GIF.set(call)
    });
    api.route("interfaces", "gif_settings", "del_item", |call| {
        GIF.del(call)
    });
    api.route("interfaces", "gif_settings", "get_if_options", |call| {
        GIF.if_options(call)
    });
    api.route("interfaces", "gif_settings", "reconfigure", |call| {
        GIF.reconfigure(call)
    });
}

pub(super) type Action = Pin<Box<dyn Future<Output = Reply> + Send>>;

impl Tunnel {
    pub(super) fn search(self, call: Call) -> Action {
        Box::pin(self.model.search_base(call, self.kind, None, Some("descr")))
    }

    pub(super) fn get(self, call: Call) -> Action {
        let uuid = param(&call, 0);
        Box::pin(self.model.get_base(call, self.kind, self.kind, uuid))
    }

    pub(super) fn add(self, call: Call) -> Action {
        Box::pin(self.model.edit(call, move |edit| self.add_item(edit)))
    }

    pub(super) fn set(self, call: Call) -> Action {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(
            self.model
                .edit(call, move |edit| self.set_item(edit, &uuid)),
        )
    }

    pub(super) fn del(self, call: Call) -> Action {
        let uuids = param(&call, 0).unwrap_or_default();
        if call.method != Method::POST {
            return Box::pin(async { Reply::Json(StatusCode::OK, failed()) });
        }
        Box::pin(
            self.model
                .edit(call, move |edit| self.del_item(edit, &uuids)),
        )
    }

    /// `getIfOptionsAction()`, on a GET.
    pub(super) fn if_options(self, call: Call) -> Action {
        Box::pin(ModelController::run(call, |state, call| {
            if call.method != Method::GET {
                return Ok(json!({ "status": "failed" }));
            }
            let doc = ferrowall_model::Config::open(&state.config_path)?.document;
            Ok(if_options(&doc, &call.catalog))
        }))
    }

    /// `reconfigureAction()`: the configure action, on a POST.
    pub(super) fn reconfigure(self, call: Call) -> Action {
        Box::pin(ModelController::run(call, move |state, call| {
            if call.method != Method::POST {
                return Ok(json!({ "status": "failed" }));
            }
            let _ = state.configd.configd_run(self.configure);
            crate::base::api_controller_base::run_interface_registration(state);
            Ok(json!({ "status": "ok" }))
        }))
    }

    fn todo(self) -> String {
        format!(".{}.todo", self.kind)
    }

    fn add_item(self, edit: &mut Edit) -> Outcome {
        let device = first_free(edit, self.kind, self.device, self.kind);
        let overlay = json!({ self.device: device });
        let result = edit.add_base(self.kind, self.kind, &Saving::default(), Some(&overlay))?;
        if result["result"] != "failed" {
            stash(edit, &self.todo(), &device)?;
        }
        Ok(result)
    }

    /// "not allowed to change gif interface name"
    fn set_item(self, edit: &mut Edit, uuid: &str) -> Outcome {
        let kept = stored(edit, &format!("{}.{uuid}.{}", self.kind, self.device));
        let overlay = kept.as_ref().map(|device| json!({ self.device: device }));
        let result = edit.set_base(
            self.kind,
            self.kind,
            Some(uuid),
            &Saving::default(),
            overlay.as_ref(),
        )?;
        if result["result"] != "failed" {
            let device =
                kept.unwrap_or_else(|| crate::php::string(&edit.call.post[self.kind][self.device]));
            stash(edit, &self.todo(), &device)?;
        }
        Ok(result)
    }

    fn del_item(self, edit: &mut Edit, uuids: &str) -> Outcome {
        let mut removed = Vec::new();
        for uuid in uuids.split(',').filter(|_| !uuids.is_empty()) {
            // 26.7.10: only the tunnels found are queued for the reconfigure.
            let Some(device) = stored(edit, &format!("{}.{uuid}.{}", self.kind, self.device))
            else {
                continue;
            };
            if let Some((key, text)) = assigned_as(edit.document(), &device) {
                return Err(Failure::User {
                    message: ferrowall_model::sprintf(
                        edit.ctx.catalog.gettext(self.in_use),
                        &[&key, &text],
                    ),
                    title: edit.ctx.catalog.gettext(self.in_use_title).to_string(),
                });
            }
            removed.push(device);
        }
        let result = edit.del_base(self.kind, uuids)?;
        if result["result"] != "failed" {
            for device in removed {
                stash(edit, &self.todo(), &device)?;
            }
        }
        Ok(result)
    }
}

/// `getIfOptionsAction()`: "Manual address", then LinkAddressField's option groups.
fn if_options(
    doc: &ferrowall_model::Document,
    catalog: &ferrowall_model::gettext::Catalog,
) -> Value {
    let mut options = Map::new();
    options.insert(
        "single".into(),
        json!({ "label": catalog.gettext("Manual address") }),
    );
    if let Value::Object(groups) =
        ferrowall_model::fields::interfaces::link_address_options(doc, catalog)
    {
        options.extend(groups);
    }
    Value::Object(options)
}
