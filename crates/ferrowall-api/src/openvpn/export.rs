//! `controllers/OPNsense/OpenVPN/Api/ExportController.php`: Client Export. The servers and
//! their presets, the accounts of a server's CA, the templates, the presets' validation and
//! store, and the download: `downloadAction()`'s config assembled here from the instance,
//! the certificates and the presets, and the file made by the OpenVPN helper
//! (`port/files/ferrowall-openvpn.php`) with PHP's own `Store::getCertificate()` and export
//! providers. Both helper steps take their input from a 0600 file, so the client's key and
//! the PKCS#12 password are never a configd argument.
//!
//! As PHP's, the presets copied over the server's settings are every field of the preset,
//! empty ones too (upstream-php-bugs #55: `$value !== ""` compares the field object).

use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::param;
use crate::base::api_mutable_model_controller_base::{
    parameter, with_context, Edit, Failure, ModelController, Outcome,
};
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::AppState;
use ferrowall_model::fields::Field;
use ferrowall_model::{Backend, Config, Document, Element, Model};

const EXPORT: ModelController = ModelController {
    class: r"OPNsense\OpenVPN\Export",
    name: "openvpn_export",
    save_requires_admin: false,
};

const OPENVPN: ModelController = ModelController {
    class: ferrowall_model::openvpn::CLASS,
    name: "instance",
    save_requires_admin: false,
};

const CERTIFICATES: ModelController = ModelController {
    class: r"OPNsense\Trust\Cert",
    name: "cert",
    save_requires_admin: false,
};

const SERVERS: &str = "servers.server";

/// The export providers `ExportFactory::listProviders()` finds, in its glob's order: each
/// class, its name (translated) and its supported options.
const TEMPLATES: [(&str, &str, &[&str]); 3] = [
    (
        "ArchiveOpenVPN",
        "Archive",
        &[
            "plain_config",
            "p12_password",
            "random_local_port",
            "auth_nocache",
            "cryptoapi",
            "static_challenge",
        ],
    ),
    (
        "PlainOpenVPN",
        "File Only",
        &[
            "plain_config",
            "random_local_port",
            "auth_nocache",
            "cryptoapi",
            "static_challenge",
        ],
    ),
    (
        "ViscosityVisz",
        "Viscosity (visz)",
        &[
            "plain_config",
            "p12_password",
            "random_local_port",
            "auth_nocache",
            "cryptoapi",
            "static_challenge",
        ],
    ),
];

pub(super) fn routes(api: &mut Endpoints) {
    api.route("openvpn", "export", "providers", |call| {
        Box::pin(providers(call))
    });
    api.route("openvpn", "export", "accounts", |call| {
        Box::pin(accounts(call))
    });
    api.route("openvpn", "export", "templates", |call| {
        Box::pin(templates(call))
    });
    api.route("openvpn", "export", "validate_presets", |call| {
        Box::pin(presets(call, false))
    });
    api.route("openvpn", "export", "store_presets", |call| {
        Box::pin(presets(call, true))
    });
    api.route("openvpn", "export", "download", |call| {
        Box::pin(download(call))
    });
}

fn text(element: &Element, tag: &str) -> String {
    element.child(tag).map(Element::text).unwrap_or_default()
}

/// `!empty($element->tag)`: the child exists with text other than "" and "0".
fn set(element: &Element, tag: &str) -> bool {
    !crate::php::empty_text(&text(element, tag))
}

fn value(item: &Field, tag: &str) -> String {
    item.child(tag)
        .map(|field| field.value().to_string())
        .unwrap_or_default()
}

/// `openvpnServers()`: the enabled legacy servers, then the enabled server instances.
fn servers(doc: &Document, model: &Model) -> Vec<Map<String, Value>> {
    let mut found = Vec::new();
    for server in doc
        .root
        .child("openvpn")
        .into_iter()
        .flat_map(|openvpn| openvpn.children_named("openvpn-server"))
    {
        // `!empty($server)`: an element with nothing in it is left out.
        if server.elements().next().is_none() && server.text().is_empty() {
            continue;
        }
        if set(server, "disable") {
            continue;
        }
        // `empty($server->description)`: SimpleXML takes a missing, empty or "0" one as empty.
        let description = text(server, "description");
        let name = format!(
            "{} {}:{}",
            if crate::php::empty_text(&description) {
                "server"
            } else {
                &description
            },
            text(server, "protocol"),
            text(server, "local_port")
        );
        let mut entry = Map::new();
        entry.insert("name".into(), json!(name));
        entry.insert("mode".into(), json!(text(server, "mode")));
        entry.insert("vpnid".into(), json!(text(server, "vpnid")));
        found.push(entry);
    }
    if let Some(instances) = model.get_node_by_reference("Instances.Instance") {
        for (uuid, node) in instances.items() {
            if crate::php::empty_text(&value(node, "enabled")) || value(node, "role") != "server" {
                continue;
            }
            // `empty($node->description)` tests the field object, never empty: an instance
            // without a description is named " <proto>:<port>" (upstream-php-bugs #56).
            let name = format!(
                "{} {}:{}",
                value(node, "description"),
                value(node, "proto"),
                value(node, "port")
            );
            let mode = if crate::php::empty_text(&value(node, "authmode")) {
                ""
            } else {
                "server_tls_user"
            };
            let mut entry = Map::new();
            entry.insert("name".into(), json!(name));
            entry.insert("mode".into(), json!(mode));
            entry.insert("vpnid".into(), json!(uuid));
            found.push(entry);
        }
    }
    found
}

/// `getServer($vpnid)`: the preset whose vpnid is `vpnid`, else a new one with it (in this
/// request's model only, until a store saves it). Its reference.
fn preset(model: &mut Model, vpnid: &str) -> Result<String, Failure> {
    let servers = model
        .get_node_by_reference_mut(SERVERS)
        .ok_or_else(|| Failure::from(ferrowall_model::Error::Model(format!("no {SERVERS}"))))?;
    if let Some((_, item)) = servers
        .items()
        .find(|(_, item)| crate::php::loose_eq(&value(item, "vpnid"), vpnid))
    {
        return Ok(item.state.reference.clone());
    }
    let item = servers.add(None)?;
    if let Some(field) = item.child_mut("vpnid") {
        field.set_value(vpnid);
    }
    Ok(item.state.reference.clone())
}

/// The preset's fields and values, as `iterateItems()` gives them.
fn preset_values(model: &Model, reference: &str) -> Vec<(String, String)> {
    model
        .get_node_by_reference(reference)
        .map(|item| {
            item.items()
                .map(|(key, field)| (key.to_string(), field.value().to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// `getInterfaces()`: each configured interface's `interface list ifconfig` entry.
fn interfaces(state: &AppState, doc: &Document) -> Map<String, Value> {
    let ifconfig: Value = state
        .configd
        .configd_run("interface list ifconfig")
        .ok()
        .and_then(|answer| serde_json::from_str(&answer).ok())
        .unwrap_or(Value::Null);
    let mut found = Map::new();
    if let Some(configured) = doc.root.child("interfaces") {
        for (key, node) in configured.elements().map(|node| (node.name.clone(), node)) {
            let device = text(node, "if");
            let entry = match ifconfig.get(&device) {
                Some(entry) if !crate::php::empty(Some(entry)) => entry.clone(),
                _ => json!([]),
            };
            found.insert(key, entry);
        }
    }
    found
}

/// `configuredSettings($vpnid)`: the preset's hostname (else the server's interface
/// address, for a legacy server), then each preset field, the server's own value where the
/// preset has none.
fn configured(
    state: &AppState,
    doc: &Document,
    export: &mut Model,
    server: Option<&Map<String, Value>>,
    vpnid: &str,
) -> Result<Map<String, Value>, Failure> {
    let reference = preset(export, vpnid)?;
    let values = preset_values(export, &reference);
    let mut result = Map::new();
    let own = |key: &str| server.and_then(|server| server.get(key)).cloned();
    let hostname = values
        .iter()
        .find(|(key, _)| key == "hostname")
        .map(|(_, value)| value.clone())
        .unwrap_or_default();
    let interface = own("interface")
        .map(|value| crate::php::string(&value))
        .unwrap_or_default();
    if !crate::php::empty_text(&hostname) {
        result.insert("hostname".into(), json!(hostname));
    } else if !crate::php::empty_text(&interface) {
        let all = interfaces(state, doc);
        if let Some(found) = all
            .get(&interface)
            .filter(|found| !crate::php::empty(Some(found)))
        {
            let protocol = own("protocol")
                .map(|p| crate::php::string(&p))
                .unwrap_or_default();
            let family = if protocol.contains('6') {
                "ipv6"
            } else {
                "ipv4"
            };
            if let Some(address) = found[family].get(0).map(|first| first["ipaddr"].clone()) {
                if !crate::php::empty(found.get(family)) {
                    result.insert("hostname".into(), address);
                }
            }
        }
    }
    for (field, value) in values {
        if !crate::php::empty_text(&value) {
            result.insert(field, json!(value));
        } else if !crate::php::empty(own(&field).as_ref()) || !result.contains_key(&field) {
            result.insert(field.clone(), own(&field).unwrap_or(Value::Null));
        }
    }
    Ok(result)
}

/// `providersAction()`: each enabled server with its configured settings, by vpnid.
async fn providers(call: Call) -> Reply {
    ModelController::run(call, |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        with_context(state, &doc, &call.catalog, |ctx| {
            let openvpn = OPENVPN.load(state, ctx)?;
            let mut export = EXPORT.load(state, ctx)?;
            let mut result = Map::new();
            for mut server in servers(&doc, &openvpn) {
                let vpnid = crate::php::string(&server["vpnid"]);
                let instance =
                    ferrowall_model::openvpn::instance_by_id(&openvpn, ctx, &vpnid, None);
                for (key, entry) in configured(state, &doc, &mut export, instance.as_ref(), &vpnid)?
                {
                    server.insert(key, entry);
                }
                result.insert(vpnid, Value::Object(server));
            }
            Ok(crate::php::array(result))
        })
    })
    .await
}

/// `accountsAction($vpnid)`: "(none)", then each certificate of the server's CA, with the
/// local user its common name names (a user or combined certificate only).
async fn accounts(call: Call) -> Reply {
    let vpnid = param(&call, 0);
    ModelController::run(call, move |state, call| {
        let doc = Config::open(&state.config_path)?.document;
        let mut result = Map::new();
        result.insert(
            String::new(),
            json!({
                "description": call.catalog.gettext("(none) Exclude certificate from export"),
                "users": [],
            }),
        );
        with_context(state, &doc, &call.catalog, |ctx| {
            let openvpn = OPENVPN.load(state, ctx)?;
            let Some(server) = vpnid.as_deref().and_then(|vpnid| {
                ferrowall_model::openvpn::instance_by_id(&openvpn, ctx, vpnid, None)
            }) else {
                return Ok(());
            };
            let usernames: Vec<String> = doc
                .root
                .child("system")
                .into_iter()
                .flat_map(|system| system.children_named("user"))
                .map(|user| text(user, "name"))
                .collect();
            let caref = server.get("caref").cloned().unwrap_or(Value::Null);
            let certificates = CERTIFICATES.load(state, ctx)?;
            let Some(certs) = certificates.get_node_by_reference("cert") else {
                return Ok(());
            };
            for (_, cert) in certs.items() {
                // `$cert->caref == $server['caref']`: a field object is never equal to null.
                let matches = match &caref {
                    Value::Null => false,
                    other => {
                        crate::php::loose_eq(&value(cert, "caref"), &crate::php::string(other))
                    }
                };
                if !matches {
                    continue;
                }
                let common_name = value(cert, "commonname");
                let mut users = Vec::new();
                if usernames
                    .iter()
                    .any(|name| crate::php::loose_eq(name, &common_name))
                    && ["usr_cert", "combined_server_client"]
                        .contains(&value(cert, "cert_type").as_str())
                {
                    users.push(json!(common_name));
                }
                result.insert(
                    value(cert, "refid"),
                    json!({"description": value(cert, "descr"), "users": users}),
                );
            }
            Ok::<(), Failure>(())
        })?;
        Ok(Value::Object(result))
    })
    .await
}

/// `templatesAction()`.
async fn templates(call: Call) -> Reply {
    let mut result = Map::new();
    for (class, name, options) in TEMPLATES {
        result.insert(
            class.into(),
            json!({"name": call.catalog.gettext(name), "supportedOptions": options}),
        );
    }
    Reply::Json(StatusCode::OK, Value::Object(result))
}

/// `validatePresetsAction($vpnid)` over `edit`'s model: the posted `openvpn_export` values
/// set on the server's preset, whether any changed it, and the model's messages for the
/// changed fields, the preset's named `openvpn_export.<field>`.
fn validate(edit: &mut Edit, vpnid: &str) -> Result<Map<String, Value>, Failure> {
    let mut result = Map::new();
    result.insert("result".into(), json!("ok"));
    result.insert("changed".into(), json!(false));
    let reference = preset(&mut edit.model, vpnid)?;
    let posted = edit.call.post.get("openvpn_export").cloned();
    let mut changed = false;
    if let Some(Value::Object(posted)) = posted {
        let item = edit
            .model
            .get_node_by_reference_mut(&reference)
            .ok_or_else(|| Failure::from(ferrowall_model::Error::Model(reference.clone())))?;
        for (key, posted) in posted {
            if let Some(field) = item.child_mut(&key) {
                field.set_value(&crate::php::string(&posted));
                changed = changed || field.is_changed();
            }
        }
    }
    result.insert("changed".into(), json!(changed));
    let messages = edit.model.perform_validation(edit.ctx, false);
    if !messages.is_empty() {
        result.insert("result".into(), json!("failed"));
        let mut validations = Map::new();
        for message in messages {
            let field = message.field.replace(&reference, "openvpn_export");
            validations.insert(field, json!(message.message));
        }
        result.insert("validations".into(), Value::Object(validations));
    }
    Ok(result)
}

/// `storePresetsAction($vpnid)`: validated, and saved when valid and changed; a read-only
/// user is refused only then (26.7.11: an unchanged store answers as the validation does).
fn store(edit: &mut Edit, vpnid: &str) -> Result<Map<String, Value>, Failure> {
    let result = validate(edit, vpnid)?;
    if result["result"] == "ok" && result["changed"] == true {
        {
            let (_, _, state, call, _) = edit.parts();
            crate::base::api_mutable_model_controller_base::throw_read_only(state, call)?;
        }
        edit.save()?;
    }
    Ok(result)
}

/// `validatePresetsAction()` and `storePresetsAction()`: nothing but `result` without a POST.
async fn presets(call: Call, saving: bool) -> Reply {
    if call.method != Method::POST {
        let empty = if saving { "failed" } else { "" };
        return Reply::Json(StatusCode::OK, json!({"result": empty}));
    }
    let vpnid = param(&call, 0).unwrap_or_default();
    EXPORT
        .edit(call, move |edit| {
            let result = if saving {
                store(edit, &vpnid)?
            } else {
                validate(edit, &vpnid)?
            };
            Ok(Value::Object(result))
        })
        .await
}

/// One step of the OpenVPN helper.
fn helper(edit: &mut Edit, step: &str, input: &Value) -> Result<Value, Failure> {
    let (_, _, state, _, ctx) = edit.parts();
    Ok(ferrowall_model::trust::helper(
        &state.configd,
        ctx.system.trust_dir(),
        "openvpn",
        step,
        input,
    )?)
}

/// `downloadAction($vpnid, $certref)`.
async fn download(call: Call) -> Reply {
    if call.method != Method::POST {
        return Reply::Json(StatusCode::OK, json!({"result": "failed"}));
    }
    let vpnid = param(&call, 0).unwrap_or_default();
    let certref = param(&call, 1);
    EXPORT
        .edit(call, move |edit| exported(edit, &vpnid, certref.as_deref()))
        .await
}

fn exported(edit: &mut Edit, vpnid: &str, certref: Option<&str>) -> Outcome {
    let server = {
        let (_, _, state, _, ctx) = edit.parts();
        let openvpn = OPENVPN.load(state, ctx)?;
        ferrowall_model::openvpn::instance_by_id(&openvpn, ctx, vpnid, None)
    };
    let Some(server) = server else {
        return Ok(json!({"result": "failed"}));
    };
    let mut config = server.clone();
    config.insert("server_ca_chain".into(), json!(""));
    config.insert("server_subject_name".into(), Value::Null);
    config.insert("server_cert_is_srv".into(), Value::Null);
    let server_certref = server
        .get("certref")
        .map(crate::php::string)
        .unwrap_or_default();
    let certificates = helper(
        edit,
        "certificates",
        &json!({
            "server": if crate::php::empty_text(&server_certref) { Value::Null } else { json!(server_certref) },
            "client": certref,
        }),
    )?;
    if let Some(found) = certificates["server"].as_object() {
        config.insert("server_cert_is_srv".into(), found["is_server"].clone());
        config.insert("server_subject_name".into(), found["name"].clone());
        config.insert("server_subject".into(), found["subject"].clone());
        if !crate::php::empty(found.get("ca_chain")) {
            config.insert("server_ca_chain".into(), found["ca_chain"].clone());
        }
    }
    if certref.is_some() {
        client_fields(
            &mut config,
            certificates["client"].as_object(),
            &server,
            &edit.call.catalog,
        )?;
    }
    let mut response = json!({"result": "failed"});
    let posted = parameter(edit.call, "openvpn_export");
    if edit.call.post.get("openvpn_export").is_some() {
        response = Value::Object(store(edit, vpnid)?);
        // "p12 password shouldn't be saved to the config"
        let password = posted
            .as_ref()
            .and_then(|posted| posted.get("p12_password"))
            .cloned();
        if !crate::php::empty(password.as_ref()) {
            config.insert("p12_password".into(), password.unwrap_or_default());
        }
    }
    let reference = preset(&mut edit.model, vpnid)?;
    for (key, preset) in preset_values(&edit.model, &reference) {
        config.insert(key, json!(preset));
    }
    if response["result"] == "ok" {
        let file = helper(edit, "export", &json!({"config": config}))?;
        if let Some(thrown) = file.get("exception") {
            return Err(Failure::User {
                message: crate::php::string(&thrown["message"]),
                title: crate::php::string(&thrown["title"]),
            });
        }
        if file.get("filename").is_some() {
            for key in ["filename", "filetype", "content"] {
                response[key] = file[key].clone();
            }
        }
    }
    Ok(response)
}

/// The client certificate's part of `downloadAction()`: refused when it isn't of the
/// server's CA or not a client certificate (26.7.10: `$cert['caref'] != $server['caref']`,
/// loose, a missing CA null); its CN, certificate and key into `config` when it has a CN;
/// "Client certificate not found" without one.
fn client_fields(
    config: &mut Map<String, Value>,
    client: Option<&Map<String, Value>>,
    server: &Map<String, Value>,
    catalog: &ferrowall_model::gettext::Catalog,
) -> Result<(), Failure> {
    if let Some(client) = client {
        let caref = client.get("caref").cloned().unwrap_or(Value::Null);
        let server_caref = server.get("caref").cloned().unwrap_or(Value::Null);
        let kind = client
            .get("cert_type")
            .map(crate::php::string)
            .unwrap_or_default();
        // null against a string compares as "" (PHP 8's null == "" loose rule)
        if !crate::php::loose_eq(
            &crate::php::string(&caref),
            &crate::php::string(&server_caref),
        ) || !["usr_cert", "combined_server_client"].contains(&kind.as_str())
        {
            return Err(Failure::User {
                message: catalog
                    .gettext("Certificate does not belong to server CA")
                    .into(),
                title: catalog.gettext("OpenVPN export").into(),
            });
        }
        if !crate::php::empty(client.get("cn")) {
            config.insert("client_cn".into(), client["cn"].clone());
            config.insert("client_crt".into(), client["crt"].clone());
            config.insert("client_prv".into(), client["prv"].clone());
        }
    }
    if crate::php::empty(config.get("client_cn")) {
        return Err(Failure::User {
            message: catalog.gettext("Client certificate not found").into(),
            title: catalog.gettext("OpenVPN export").into(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::TEMPLATES;

    #[test]
    fn the_templates_are_the_three_providers_in_glob_order() {
        let classes: Vec<&str> = TEMPLATES.iter().map(|(class, _, _)| *class).collect();
        let mut sorted = classes.clone();
        sorted.sort_unstable();
        assert_eq!(classes, sorted);
    }
}
