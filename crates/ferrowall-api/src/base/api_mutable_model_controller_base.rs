//! `controllers/OPNsense/Base/ApiMutableModelControllerBase.php`: the actions a controller
//! over one model offers (get, set, search, and add, get, set, delete and toggle for an
//! array's items), and its save path: `Config::lock()` before the model is loaded, the
//! read-only check, `serializeToConfig()` and `Config::save()` with the caller's revision.

use std::sync::Arc;

use ferrowall_model::gettext::Catalog;
use ferrowall_model::{
    Backend, Config, Context, Document, Error, Field, InstalledModels, Model, ModelDefinition,
};
use hyper::{Method, StatusCode};
use serde_json::{json, Map, Value};

use super::ui_model_grid::{fetch, Query};
use crate::backend::PerRequest;
use crate::mvc::request::parse_str;
use crate::mvc::response::htmlspecialchars_quotes;
use crate::mvc::router::{Call, Reply};
use crate::AppState;

/// A controller's model: `$internalModelClass` and `$internalModelName`.
#[derive(Debug, Clone, Copy)]
pub struct ModelController {
    pub class: &'static str,
    pub name: &'static str,
    /// `$internalSaveRequiresAdmin`: every save needs the page-all privilege
    /// (`throwNotFullAdmin()`), after the read-only check.
    pub save_requires_admin: bool,
}

/// Why an action stopped: a `UserException` (answered 500 with its message and title, as
/// 26.7's api.php does), or anything else (500, details in the log).
pub enum Failure {
    User { message: String, title: String },
    Other(Error),
}

impl Failure {
    /// `throw new UserException($message)`, without a title.
    pub fn user(message: impl Into<String>) -> Failure {
        Failure::User {
            message: message.into(),
            title: String::new(),
        }
    }
}

impl From<Error> for Failure {
    fn from(err: Error) -> Failure {
        Failure::Other(err)
    }
}

pub type Outcome = Result<Value, Failure>;

/// What a controller's `setBaseHook()` works with: the model with the item just set, the
/// item's reference, and the locked config, into which another model's changes go before
/// the save (as `$groupmdl->serializeToConfig()` does).
pub struct Hooked<'a> {
    pub state: &'a AppState,
    pub call: &'a Call,
    pub ctx: &'a Context<'a>,
    pub model: &'a mut Model,
    pub reference: &'a str,
    pub document: &'a mut Document,
}

/// `setBaseHook()`: runs after validation, before the save; a `Failure` stops the save.
pub type Hook = fn(&mut Hooked) -> Result<(), Failure>;

/// How a controller's add and set save: its hook, and `setSaveAuditMessage()`'s message.
#[derive(Default)]
pub struct Saving {
    pub hook: Option<Hook>,
    pub audit: Option<String>,
}

impl Saving {
    fn hook(
        &self,
        state: &AppState,
        call: &Call,
        ctx: &Context,
        model: &mut Model,
        reference: &str,
        document: &mut Document,
    ) -> Result<(), Failure> {
        let Some(hook) = self.hook else {
            return Ok(());
        };
        hook(&mut Hooked {
            state,
            call,
            ctx,
            model,
            reference,
            document,
        })
    }
}

/// A controller's own action over its model, as a PHP controller's action works with
/// `$this->getModel()`: the model loaded from the locked config, its context, and the
/// base's validation and save.
pub struct Edit<'a> {
    pub model: Model,
    pub ctx: &'a Context<'a>,
    pub call: &'a Call,
    controller: ModelController,
    state: &'a AppState,
    config: &'a mut Config,
    /// `setSaveAuditMessage()`: the description the saved revision carries.
    pub audit: Option<String>,
}

impl Edit<'_> {
    /// The server, for a controller's own configd calls within the action.
    pub fn state(&self) -> &AppState {
        self.state
    }

    /// `validate($node, $prefix)`, changed fields only, as the base's actions call it.
    pub fn validate(&self, node: Option<&str>, prefix: Option<&str>) -> Map<String, Value> {
        self.controller
            .validate(self.state, &self.model, self.ctx, node, prefix, false)
    }

    /// `save()`, with the model's own validation as `serializeToConfig()` runs it.
    pub fn save(&mut self) -> Outcome {
        self.controller.save(
            self.state,
            self.call,
            self.config,
            &self.model,
            self.ctx,
            (false, self.audit.as_deref()),
        )
    }

    /// `save(false, true)`: the model saved without its own validation, as the base's
    /// add, set and delete save it.
    pub fn save_unvalidated(&mut self) -> Outcome {
        self.controller.save(
            self.state,
            self.call,
            self.config,
            &self.model,
            self.ctx,
            (true, self.audit.as_deref()),
        )
    }

    /// `$mdl->serializeToConfig(false, true)` then `Config::getInstance()->save()`, with no
    /// read-only check: for an action that saves a user's own preference regardless (menu
    /// favourites). False when the model wrote nothing.
    pub fn save_ignoring_read_only(&mut self) -> Result<bool, Failure> {
        if !self
            .model
            .serialize_to_config(&mut self.config.document, self.ctx, false, true)?
        {
            return Ok(false);
        }
        self.config.save(&self.call.revision(None))?;
        Ok(true)
    }

    /// `Config::getInstance()->save()`: the locked config as other models left it, saved
    /// whatever this controller's own model holds (refused for a read-only user).
    pub fn save_config(&mut self) -> Outcome {
        crate::guard::api(self.state, self.call)?;
        let user = self
            .call
            .user
            .as_ref()
            .map_or("", |user| user.name.as_str());
        if self.state.acl().has_privilege(
            &self.config.document,
            user,
            "user-config-readonly",
            Some(self.call.remote),
        ) {
            return Err(Failure::User {
                message: format!("User {user} denied for write access (user-config-readonly set)"),
                title: "General access".into(),
            });
        }
        self.config.save(&self.call.revision(self.audit.clone()))?;
        Ok(json!({ "result": "saved" }))
    }

    /// The model loaded again from the locked config (`$this->modelHandle = null`).
    pub fn reload(&mut self) -> Result<(), Error> {
        self.model = self.controller.load(self.state, self.ctx)?;
        Ok(())
    }

    /// The model, the locked config, and what a `setBaseHook()` needs besides, at once.
    pub fn parts(&mut self) -> (&mut Model, &mut Document, &AppState, &Call, &Context<'_>) {
        (
            &mut self.model,
            &mut self.config.document,
            self.state,
            self.call,
            self.ctx,
        )
    }

    /// The locked config as it will be saved: another model's changes go into it first.
    pub fn document(&mut self) -> &mut Document {
        &mut self.config.document
    }

    /// `BaseModel::Default()`: the model as an empty config would load it, its fields at
    /// their defaults, for the action to fill and save.
    pub fn default_model(&mut self) -> Result<(), Error> {
        let empty = Document::parse("<opnsense/>")?;
        let ctx = Context {
            document: &empty,
            ..*self.ctx
        };
        self.model = self.controller.load(self.state, &ctx)?;
        Ok(())
    }

    /// `setAction()` within this action, the model then holding what was posted.
    pub fn set_action(&mut self) -> Outcome {
        if self.call.method != Method::POST {
            return Ok(failed());
        }
        if let Some(values) = self.call.post.get(self.controller.name) {
            self.model.set_nodes(values)?;
        }
        let result = self
            .controller
            .validate(self.state, &self.model, self.ctx, None, None, false);
        if result["result"] == json!("") {
            return self.controller.save(
                self.state,
                self.call,
                self.config,
                &self.model,
                self.ctx,
                (true, None),
            );
        }
        Ok(Value::Object(result))
    }

    /// `addBase($post_field, $path, $overlay)` within this action: a new item from the
    /// posted values, then the overlay's (`setNodes()` again), validated as an item and saved.
    pub fn add_base(
        &mut self,
        post_field: &str,
        path: &str,
        saving: &Saving,
        overlay: Option<&Value>,
    ) -> Outcome {
        if !has_post(self.call, post_field) {
            return Ok(failed());
        }
        let array = self
            .model
            .get_node_by_reference_mut(path)
            .ok_or_else(|| Error::Model(format!("no {path}")))?;
        let item: &mut Field = array.add(None)?;
        item.set_nodes(self.call.post.get(post_field).unwrap_or(&Value::Null))?;
        if let Some(overlay) = overlay {
            item.set_nodes(overlay)?;
        }
        let reference = item.state.reference.clone();
        let uuid = item.attribute("uuid").unwrap_or_default().to_string();
        // What the fields' own setValue() does elsewhere in the model (Unbound's aliases).
        self.model.reflect(&reference);
        match self.validated_save(&reference, post_field, saving, false)? {
            Some(failed) => Ok(failed),
            None => Ok(json!({ "result": "saved", "uuid": uuid })),
        }
    }

    /// `setBase($post_field, $path, $uuid, $overlay)` within this action: the item's posted
    /// values (a new item when a valid uuid isn't found), then the overlay's, validated in
    /// full as an item and saved.
    pub fn set_base(
        &mut self,
        post_field: &str,
        path: &str,
        uuid: Option<&str>,
        saving: &Saving,
        overlay: Option<&Value>,
    ) -> Outcome {
        let Some(uuid) = uuid.filter(|uuid| !uuid.is_empty()) else {
            return Ok(failed());
        };
        if !has_post(self.call, post_field) {
            return Ok(failed());
        }
        let reference = format!("{path}.{uuid}");
        if self.model.get_node_by_reference(&reference).is_none() {
            if !is_uuid(uuid) {
                return Ok(failed());
            }
            match self.model.get_node_by_reference_mut(path) {
                Some(array) if array.is_array() => {
                    array.add(Some(uuid))?;
                }
                _ => return Ok(failed()),
            }
        }
        let item = self
            .model
            .get_node_by_reference_mut(&reference)
            .ok_or_else(|| Error::Model(format!("no {reference}")))?;
        item.set_nodes(self.call.post.get(post_field).unwrap_or(&Value::Null))?;
        if let Some(overlay) = overlay {
            item.set_nodes(overlay)?;
        }
        self.model.reflect(&reference);
        match self.validated_save(&reference, post_field, saving, true)? {
            Some(failed) => Ok(failed),
            None => Ok(json!({ "result": "saved" })),
        }
    }

    /// The item's validation (in full for a set), then the hook and the save; the failed
    /// answer when a field didn't validate.
    fn validated_save(
        &mut self,
        reference: &str,
        post_field: &str,
        saving: &Saving,
        full: bool,
    ) -> Result<Option<Value>, Failure> {
        let mut result = self.controller.validate(
            self.state,
            &self.model,
            self.ctx,
            Some(reference),
            Some(post_field),
            full,
        );
        if result.contains_key("validations") {
            result.insert("result".into(), json!("failed"));
            return Ok(Some(Value::Object(result)));
        }
        // What the model's own validation stored as it ran (in full for a set: every Monit
        // test's type from its condition), as PHP's pass leaves the model.
        self.model.derive(self.ctx, full);
        // `setAuditMetadata($node)`, before the hook: "<user>@<REMOTE_ADDR>".
        let username = format!(
            "{}@{}",
            crate::auth::group::user_name(self.call),
            self.call.remote
        );
        if let Some(item) = self.model.get_node_by_reference_mut(reference) {
            item.set_audit_metadata(
                &username,
                &format!("{SCRIPT_NAME} made changes"),
                microtime(),
            );
        }
        saving.hook(
            self.state,
            self.call,
            self.ctx,
            &mut self.model,
            reference,
            &mut self.config.document,
        )?;
        self.controller.save(
            self.state,
            self.call,
            self.config,
            &self.model,
            self.ctx,
            (true, saving.audit.as_deref()),
        )?;
        Ok(None)
    }

    /// `delBase($path, $uuids)` with `$internalModelUseSafeDelete`: each item refused while
    /// its uuid is used elsewhere in the MVC sections (`checkAndThrowSafeDelete()`), the
    /// title naming it by its description, `descr` or name, else its uuid.
    pub fn del_base_safe(&mut self, path: &str, uuids: &str) -> Outcome {
        if self.call.method != Method::POST {
            return Ok(failed());
        }
        for uuid in uuids.split(',').filter(|_| !uuids.is_empty()) {
            let item = self.model.get_node_by_reference(&format!("{path}.{uuid}"));
            let name = ["description", "descr", "name"]
                .iter()
                .find_map(|field| item.and_then(|item| item.child(field)))
                .map_or_else(|| uuid.to_string(), |field| field.value().to_string());
            let title = ferrowall_model::sprintf(
                self.ctx.catalog.gettext("Item %s {%s} in use by:"),
                &[path, &name],
            );
            check_value_in_use(
                &self.config.document,
                self.ctx.catalog,
                uuid,
                true,
                true,
                &[],
                Some(&title),
            )?;
        }
        self.del_base(path, uuids)
    }

    /// `importCsv($path, $payload, $keyfields)`: the CSV's records imported into the array
    /// at `path` (`importRecordSet()`) and validated; a second pass without the records that
    /// failed, saved when it validates and imported anything. The first pass's answer, with
    /// the heading as `fieldnames`.
    pub fn import_csv(&mut self, path: &str, payload: &str, keyfields: &[&str]) -> Outcome {
        self.import_csv_with(path, payload, keyfields, &|_| {})
    }

    /// `importCsv($path, $payload, $keyfields, $data_callback)`: as `import_csv()`, each
    /// record first given to `data_callback`, which may change or drop its fields.
    pub fn import_csv_with(
        &mut self,
        path: &str,
        payload: &str,
        keyfields: &[&str],
        data_callback: &RecordCallback,
    ) -> Outcome {
        let (heading, mut records) = super::csv::records(payload);
        let mut response: Option<Map<String, Value>> = None;
        for _ in 0..2 {
            self.reload()?;
            let mut result = self.import_record_set(path, &records, keyfields, data_callback)?;
            let mut seen: Vec<String> = Vec::new();
            let prefix = format!("{path}.");
            for message in self.model.perform_validation(self.ctx, false) {
                let Some(rest) = message.field.strip_prefix(&prefix) else {
                    continue;
                };
                let parts: Vec<&str> = rest.split('.').collect();
                // 26.7.10: a record the import didn't touch is left alone, valid or not.
                let Some(sequence) = result["uuids"].get(parts[0]).cloned() else {
                    continue;
                };
                if seen.contains(&message.field) {
                    continue;
                }
                seen.push(message.field.clone());
                if let Some(Value::Array(validations)) = result.get_mut("validations") {
                    validations.push(json!({
                        "sequence": sequence,
                        "message": message.message,
                        "field": parts.last().copied().unwrap_or_default(),
                    }));
                }
            }
            let invalid: Vec<usize> = result["validations"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|validation| validation["sequence"].as_u64())
                .filter_map(|index| usize::try_from(index).ok())
                .collect();
            let failed = result["validations"]
                .as_array()
                .is_some_and(|list| !list.is_empty());
            if response.is_none() {
                response = Some(result.clone());
            }
            if !failed {
                if result["inserted"] != json!(0) || result["updated"] != json!(0) {
                    self.save_unvalidated()?;
                }
                break;
            }
            let mut invalid = invalid;
            invalid.sort_unstable();
            invalid.dedup();
            for index in invalid.into_iter().rev() {
                if index < records.len() {
                    records.remove(index);
                }
            }
        }
        let mut response = response.unwrap_or_default();
        response.insert("fieldnames".into(), json!(heading));
        Ok(Value::Object(response))
    }

    /// `importRecordSet($records, $keyfields)`: each record into the item with the same key
    /// fields, or a new one (its `@uuid`, when valid); a key held by two stored items, and a
    /// bad `@uuid`, refused.
    fn import_record_set(
        &mut self,
        path: &str,
        records: &[Vec<(String, String)>],
        keyfields: &[&str],
        data_callback: &RecordCallback,
    ) -> Result<Map<String, Value>, Failure> {
        let mut validations: Vec<Value> = Vec::new();
        let (mut inserted, mut updated) = (0, 0);
        let mut uuids = Map::new();
        let key_of = |values: Vec<String>| values.join("\n");
        let mut current: Vec<(String, Option<String>)> = Vec::new();
        if !keyfields.is_empty() {
            if let Some(array) = self.model.get_node_by_reference(path) {
                for (uuid, item) in array.items().filter(|(_, item)| !item.state.is_static) {
                    let key = key_of(
                        keyfields
                            .iter()
                            .map(|field| match *field {
                                "@uuid" => uuid.to_string(),
                                field => item
                                    .child(field)
                                    .map(|f| f.value().to_string())
                                    .unwrap_or_default(),
                            })
                            .collect(),
                    );
                    match current.iter_mut().find(|(found, _)| *found == key) {
                        Some(entry) => entry.1 = None,
                        None => current.push((key, Some(uuid.to_string()))),
                    }
                }
            }
        }
        for (index, original) in records.iter().enumerate() {
            let offered = original
                .iter()
                .find(|(field, _)| field == "@uuid")
                .map(|(_, value)| value.clone())
                .unwrap_or_default();
            if !offered.is_empty() && !is_v4_uuid(&offered) {
                validations.push(json!({
                    "sequence": index,
                    "field": "@uuid",
                    "message": format!("Invalid UUID offered ({offered})"),
                }));
                continue;
            }
            let mut record = original.clone();
            data_callback(&mut record);
            let record = &record;
            let field = |name: &str| {
                record
                    .iter()
                    .find(|(field, _)| field == name)
                    .map(|(_, value)| value.clone())
                    .unwrap_or_default()
            };
            let key = key_of(keyfields.iter().map(|name| field(name)).collect());
            // A key two stored items share is held as none: PHP's `isset()` of its null is
            // false, so the record is added (its "Duplicate key entry found" never shows).
            let stored = current
                .iter()
                .find(|(found, _)| *found == key)
                .and_then(|(_, uuid)| uuid.clone());
            let uuid = match stored {
                Some(uuid) => {
                    updated += 1;
                    uuid
                }
                None => {
                    inserted += 1;
                    let array = self
                        .model
                        .get_node_by_reference_mut(path)
                        .ok_or_else(|| Error::Model(format!("no {path}")))?;
                    let item = array.add((!offered.is_empty()).then_some(offered.as_str()))?;
                    item.attribute("uuid").unwrap_or_default().to_string()
                }
            };
            uuids.insert(uuid.clone(), json!(index));
            if let Some(item) = self
                .model
                .get_node_by_reference_mut(&format!("{path}.{uuid}"))
            {
                // 26.7.10 steps into dotted names (`source.network`), a field at a time.
                for (name, content) in record {
                    let mut node = Some(&mut *item);
                    for step in name.split('.') {
                        node = node.and_then(|found| found.child_mut(step));
                    }
                    if let Some(field) = node {
                        field.set_value(content);
                    }
                }
            }
            self.model.reflect(&format!("{path}.{uuid}"));
        }
        let mut result = Map::new();
        result.insert("validations".into(), Value::Array(validations));
        result.insert("inserted".into(), json!(inserted));
        result.insert("updated".into(), json!(updated));
        result.insert("uuids".into(), Value::Object(uuids));
        Ok(result)
    }

    /// `delBase($path, $uuids)` within this action.
    pub fn del_base(&mut self, path: &str, uuids: &str) -> Outcome {
        let Some(array) = self.model.get_node_by_reference_mut(path) else {
            return Ok(failed());
        };
        let mut result = failed();
        let mut changed = false;
        for uuid in uuids.split(',').filter(|_| !uuids.is_empty()) {
            if array.del(uuid) {
                changed = true;
                result["result"] = json!("deleted");
            } else {
                result["result"] = json!("not found");
            }
        }
        if changed {
            self.controller.save(
                self.state,
                self.call,
                self.config,
                &self.model,
                self.ctx,
                (true, self.audit.as_deref()),
            )?;
        }
        Ok(result)
    }
}

/// The messages a model class's own `performValidation()` adds after its fields' own.
fn own_validation(
    state: &AppState,
    class: &str,
    model: &Model,
    ctx: &Context,
    full: bool,
) -> Vec<ferrowall_model::validation::Message> {
    match class {
        r"OPNsense\Core\Firmware" => crate::core::firmware::validation(state, model, ctx),
        r"OPNsense\Syslog\Syslog" => crate::syslog::settings::validation(model, ctx, full),
        _ => Vec::new(),
    }
}

/// A CSV record as `importRecordSet()` reads it: each heading with its field.
pub type Record = Vec<(String, String)>;

/// `importCsv()`'s `$data_callback`, given each record to change before it is imported.
pub type RecordCallback = dyn Fn(&mut Record);

pub fn failed() -> Value {
    json!({ "result": "failed" })
}

/// A request parameter as `$this->request->get()` reads it: the body first, then the query.
pub(crate) fn parameter(call: &Call, name: &str) -> Option<Value> {
    call.post
        .get(name)
        .cloned()
        .or_else(|| parse_str(&call.query).get(name).cloned())
}

fn has_post(call: &Call, name: &str) -> bool {
    call.method == Method::POST && call.post.get(name).is_some()
}

/// Runs `work` with a model context over `doc` in the call's language, off the request
/// workers' path. A read call's models take their options' configd answers from the read
/// cache (`Call::configd`).
pub(crate) fn with_context<T>(call: &Call, doc: &Document, work: impl FnOnce(&Context) -> T) -> T {
    context_over(&call.state, &call.configd(), doc, &call.catalog, work)
}

/// [`with_context`] for code outside an API call (a legacy page, a download): configd is
/// asked every time.
pub(crate) fn with_fresh_context<T>(
    state: &AppState,
    doc: &Document,
    catalog: &Catalog,
    work: impl FnOnce(&Context) -> T,
) -> T {
    context_over(state, &state.configd, doc, catalog, work)
}

fn context_over<T>(
    state: &AppState,
    backend: &dyn Backend,
    doc: &Document,
    catalog: &Catalog,
    work: impl FnOnce(&Context) -> T,
) -> T {
    let configd = PerRequest::new(backend);
    let models = InstalledModels::new(state.app_dir.join("models"));
    let ctx = Context {
        document: doc,
        system: &state.system,
        backend: &configd,
        models: &models,
        catalog,
    };
    work(&ctx)
}

/// The pattern `importRecordSet()` holds an offered `@uuid` to: a version 4 uuid in lower
/// case.
fn is_v4_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    is_uuid(text)
        && !text.bytes().any(|byte| byte.is_ascii_uppercase())
        && bytes[14] == b'4'
        && matches!(bytes[19], b'8' | b'9' | b'a' | b'b')
}

fn is_uuid(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    [8, 4, 4, 4, 12].iter().zip(&parts).all(|(length, part)| {
        part.len() == *length && part.bytes().all(|byte| byte.is_ascii_hexdigit())
    }) && parts.len() == 5
}

impl ModelController {
    pub(crate) fn load(&self, state: &AppState, ctx: &Context) -> Result<Model, Error> {
        let definition = ModelDefinition::load(&state.app_dir.join("models"), self.class)?;
        Model::load(&definition, ctx)
    }

    /// Runs `action` off the request workers and turns its outcome into a reply.
    pub(crate) async fn run(
        call: Call,
        action: impl FnOnce(&AppState, &Call) -> Outcome + Send + 'static,
    ) -> Reply {
        let state = Arc::clone(&call.state);
        let outcome = tokio::task::spawn_blocking(move || action(&state, &call)).await;
        match outcome {
            Ok(Ok(value)) => Reply::Json(StatusCode::OK, value),
            Ok(Err(Failure::User { message, title })) => Reply::Error(
                StatusCode::INTERNAL_SERVER_ERROR,
                crate::mvc::response::user_exception(&message, &title),
            ),
            Ok(Err(Failure::Other(err))) => {
                ferrowall_model::syslog::log(
                    ferrowall_model::syslog::Facility::Local4,
                    ferrowall_model::syslog::Severity::Error,
                    "api",
                    &err.to_string(),
                );
                Reply::Error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({ "errorMessage": "Unexpected error, check log for details" }),
                )
            }
            Err(_) => Reply::Error(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({ "errorMessage": "Unexpected error, check log for details" }),
            ),
        }
    }

    /// Opens `config.xml` and takes its lock before anything is read (`Config::lock()`), so
    /// a save made meanwhile by the PHP GUI is not lost.
    fn locked(state: &AppState) -> Result<Config, Error> {
        let mut config = Config::open(&state.config_path)?;
        config.lock()?;
        Ok(config)
    }

    /// `validate()`: the model's messages under `<prefix>.<field>`, or, for an item, those of
    /// that item with its reference replaced by `prefix`. A field's second message makes a
    /// list, and a message already in it isn't added twice.
    fn validate(
        &self,
        state: &AppState,
        model: &Model,
        ctx: &Context,
        node: Option<&str>,
        prefix: Option<&str>,
        full: bool,
    ) -> Map<String, Value> {
        let mut result = Map::new();
        result.insert("result".into(), json!(""));
        let prefix = prefix
            .filter(|prefix| !prefix.is_empty())
            .unwrap_or(self.name);
        let messages = model
            .perform_validation(ctx, full)
            .into_iter()
            .chain(own_validation(state, self.class, model, ctx, full));
        for message in messages {
            let field = match node {
                Some(node) if !message.field.contains(node) => continue,
                Some(node) => message.field.replace(node, prefix),
                None => format!("{prefix}.{}", message.field),
            };
            if !result.contains_key("validations") {
                result.insert("validations".into(), json!({}));
                result.insert("result".into(), json!("failed"));
            }
            let Some(Value::Object(validations)) = result.get_mut("validations") else {
                continue;
            };
            let text = Value::String(message.message);
            match validations.get_mut(&field) {
                None => {
                    validations.insert(field, text);
                }
                Some(Value::String(first)) if first.is_empty() || first == "0" => {
                    validations.insert(field, text);
                }
                Some(existing @ Value::String(_)) => {
                    let first = existing.clone();
                    let mut list = vec![first.clone()];
                    if first != text {
                        list.push(text);
                    }
                    *existing = Value::Array(list);
                }
                Some(Value::Array(list)) => {
                    if !list.contains(&text) {
                        list.push(text);
                    }
                }
                Some(_) => {}
            }
        }
        result
    }

    /// `save()`: refused for a read-only user, else the model into the config and the
    /// config saved with the caller's revision when anything changed.
    fn save(
        &self,
        state: &AppState,
        call: &Call,
        config: &mut Config,
        model: &Model,
        ctx: &Context,
        (disable_validation, audit): (bool, Option<&str>),
    ) -> Outcome {
        crate::guard::api(state, call)?;
        let user = call.user.as_ref().map_or("", |user| user.name.as_str());
        if state.acl().has_privilege(
            &config.document,
            user,
            "user-config-readonly",
            Some(call.remote),
        ) {
            return Err(Failure::User {
                message: format!("User {user} denied for write access (user-config-readonly set)"),
                title: "General access".into(),
            });
        }
        if self.save_requires_admin
            && !state
                .acl()
                .has_privilege(&config.document, user, "page-all", Some(call.remote))
        {
            return Err(Failure::User {
                message: ferrowall_model::sprintf(
                    call.catalog.gettext("User %s denied for write access due to the sensitive nature of this component (requires page-all priv)"),
                    &[user],
                ),
                title: call.catalog.gettext("General access").to_string(),
            });
        }
        if model.serialize_to_config(&mut config.document, ctx, false, disable_validation)? {
            config.save(&call.revision(audit.map(String::from)))?;
        }
        Ok(json!({ "result": "saved" }))
    }

    /// Runs a controller's own `action` over the model, loaded from the locked config, off
    /// the request workers, answering as the base's actions answer.
    pub async fn edit(
        self,
        call: Call,
        action: impl FnOnce(&mut Edit) -> Outcome + Send + 'static,
    ) -> Reply {
        Self::run(call, move |state, call| {
            let mut config = Self::locked(state)?;
            let doc = config.document.clone();
            with_context(call, &doc, |ctx| {
                let model = self.load(state, ctx)?;
                let mut edit = Edit {
                    model,
                    ctx,
                    call,
                    controller: self,
                    state,
                    config: &mut config,
                    audit: None,
                };
                action(&mut edit)
            })
        })
        .await
    }

    /// `edit()`, but the fields check against `view` of the locked config rather than the
    /// config itself, while the model loads from the config: what a lookup sees once the
    /// controller has changed the model it reads (Firewall's `Util::attachAliasObject()`).
    /// `None` from `view` sees the config as it is.
    pub async fn edit_seeing(
        self,
        call: Call,
        view: impl FnOnce(&Document, &Call) -> Option<Document> + Send + 'static,
        action: impl FnOnce(&mut Edit) -> Outcome + Send + 'static,
    ) -> Reply {
        Self::run(call, move |state, call| {
            let mut config = Self::locked(state)?;
            let doc = config.document.clone();
            let seen = view(&doc, call).unwrap_or_else(|| doc.clone());
            let model = with_context(call, &doc, |ctx| self.load(state, ctx))?;
            with_context(call, &seen, |ctx| {
                let mut edit = Edit {
                    model,
                    ctx,
                    call,
                    controller: self,
                    state,
                    config: &mut config,
                    audit: None,
                };
                action(&mut edit)
            })
        })
        .await
    }

    /// `getAction()`: the model's nodes under its name, for a GET.
    pub async fn get(self, call: Call) -> Reply {
        Self::run(call, move |state, call| self.get_action(state, call)).await
    }

    /// `getAction()`'s answer, for a controller that adds to it.
    pub fn get_action(&self, state: &AppState, call: &Call) -> Outcome {
        if call.method != Method::GET {
            return Ok(json!([]));
        }
        let doc = Config::open(&state.config_path)?.document;
        with_context(call, &doc, |ctx| {
            let model = self.load(state, ctx)?;
            Ok(json!({ self.name: model.get_nodes(ctx) }))
        })
    }

    /// `setAction()`: the posted values set, validated (changed fields only) and saved.
    pub async fn set(self, call: Call) -> Reply {
        self.edit(call, |edit| edit.set_action()).await
    }

    /// `searchBase()`: the array at `path` as grid rows. Without `fields`, the first item's
    /// fields are searched; the search phrase is HTML-escaped first, as PHP's `string` filter
    /// does, and a uuid in it searches the uuids too.
    pub async fn search_base(
        self,
        call: Call,
        path: &'static str,
        fields: Option<&'static [&'static str]>,
        default_sort: Option<&'static str>,
    ) -> Reply {
        Self::run(call, move |state, call| {
            self.search_value(state, call, path, fields, default_sort)
        })
        .await
    }

    /// `searchBase()` with the controller's `$filter_funct` over each record.
    pub async fn search_base_with(
        self,
        call: Call,
        path: &'static str,
        filter: impl Fn(&ferrowall_model::fields::Field) -> bool + Send + Sync + 'static,
    ) -> Reply {
        Self::run(call, move |state, call| {
            self.search_filtered(state, call, path, None, None, Some(&filter))
        })
        .await
    }

    /// `searchBase()`'s answer, for a controller that adds to its rows.
    pub fn search_value(
        &self,
        state: &AppState,
        call: &Call,
        path: &str,
        fields: Option<&[&str]>,
        default_sort: Option<&str>,
    ) -> Outcome {
        self.search_filtered(state, call, path, fields, default_sort, None)
    }

    pub fn search_filtered(
        &self,
        state: &AppState,
        call: &Call,
        path: &str,
        fields: Option<&[&str]>,
        default_sort: Option<&str>,
        filter: Option<&(dyn Fn(&ferrowall_model::fields::Field) -> bool + Send + Sync)>,
    ) -> Outcome {
        let doc = Config::open(&state.config_path)?.document;
        with_context(call, &doc, |ctx| {
            let model = self.load(state, ctx)?;
            Self::search_loaded(&model, ctx, call, path, fields, default_sort, filter)
        })
    }

    /// `searchBase()` over a model already loaded (and changed: IDS's rule adjustments with
    /// their rule info).
    pub fn search_loaded(
        model: &Model,
        ctx: &Context,
        call: &Call,
        path: &str,
        fields: Option<&[&str]>,
        default_sort: Option<&str>,
        filter: Option<&(dyn Fn(&ferrowall_model::fields::Field) -> bool + Send + Sync)>,
    ) -> Outcome {
        let array = model
            .get_node_by_reference(path)
            .ok_or_else(|| Error::Model(format!("no {path}")))?;
        let mut fields: Vec<String> = match fields {
            Some(fields) => fields.iter().map(|field| field.to_string()).collect(),
            None if array.is_array() => array
                .items()
                .next()
                .map(|(_, item)| item.items().map(|(key, _)| key.to_string()).collect())
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let phrase = parameter(call, "searchPhrase")
            .and_then(|value| value.as_str().map(htmlspecialchars_quotes))
            .unwrap_or_default();
        let tokens: Vec<String> = phrase
            .split(' ')
            .filter(|token| !token.is_empty() && *token != "0")
            .map(str::to_string)
            .collect();
        if tokens.iter().any(|token| is_uuid(token)) && !fields.iter().any(|field| field == "uuid")
        {
            fields.push("uuid".into());
        }
        let number = |name: &str, default: i64| {
            parameter(call, name)
                .and_then(|value| match value {
                    Value::Number(number) => number.as_i64(),
                    Value::String(text) => text.trim().parse().ok(),
                    _ => None,
                })
                .unwrap_or(default)
        };
        let (sort_by, descending) = match call.post.get("sort") {
            Some(Value::Object(sort)) if !sort.is_empty() => (
                sort.keys().cloned().collect(),
                sort.values().next() == Some(&json!("desc")),
            ),
            _ => (
                default_sort
                    .map(|field| vec![field.to_string()])
                    .unwrap_or_default(),
                false,
            ),
        };
        let query = Query {
            fields,
            items_per_page: number("rowCount", -1),
            current: number("current", 1),
            sort_by,
            descending,
            tokens,
            filter,
        };
        Ok(fetch(array, ctx, &query))
    }

    /// `getBase()`: an item's nodes under `key`, or a new item's defaults without a uuid.
    pub async fn get_base(
        self,
        call: Call,
        key: &'static str,
        path: &'static str,
        uuid: Option<String>,
    ) -> Reply {
        Self::run(call, move |state, call| {
            self.get_value(state, call, key, path, uuid.as_deref())
        })
        .await
    }

    /// `getBase()`'s answer, for a controller that adds to it.
    pub fn get_value(
        &self,
        state: &AppState,
        call: &Call,
        key: &str,
        path: &str,
        uuid: Option<&str>,
    ) -> Outcome {
        {
            let doc = Config::open(&state.config_path)?.document;
            with_context(call, &doc, |ctx| {
                let mut model = self.load(state, ctx)?;
                match uuid.filter(|uuid| !uuid.is_empty()) {
                    Some(uuid) => Ok(model
                        .get_node_by_reference(&format!("{path}.{uuid}"))
                        .map_or_else(|| json!([]), |node| json!({ key: node.get_nodes(ctx) }))),
                    None => {
                        let array = model
                            .get_node_by_reference_mut(path)
                            .ok_or_else(|| Error::Model(format!("no {path}")))?;
                        let item = array.add(None)?;
                        Ok(json!({ key: item.get_nodes(ctx) }))
                    }
                }
            })
        }
    }

    /// `addBase()`: a new item from the posted values, validated as an item and saved.
    pub async fn add_base(self, call: Call, post_field: &'static str, path: &'static str) -> Reply {
        self.add_base_with(call, post_field, path, Saving::default())
            .await
    }

    /// `addBase()` with the controller's `setBaseHook()` and audit message.
    pub async fn add_base_with(
        self,
        call: Call,
        post_field: &'static str,
        path: &'static str,
        saving: Saving,
    ) -> Reply {
        self.edit(call, move |edit| {
            edit.add_base(post_field, path, &saving, None)
        })
        .await
    }

    /// `setBase()`: an item's posted values (a new item when a valid uuid isn't found),
    /// validated in full as an item and saved.
    pub async fn set_base(
        self,
        call: Call,
        post_field: &'static str,
        path: &'static str,
        uuid: Option<String>,
    ) -> Reply {
        self.set_base_with(call, post_field, path, uuid, Saving::default())
            .await
    }

    /// `setBase()` with the controller's `setBaseHook()` and audit message.
    pub async fn set_base_with(
        self,
        call: Call,
        post_field: &'static str,
        path: &'static str,
        uuid: Option<String>,
        saving: Saving,
    ) -> Reply {
        self.edit(call, move |edit| {
            edit.set_base(post_field, path, uuid.as_deref(), &saving, None)
        })
        .await
    }

    /// `delBase()`: each of the comma-separated items removed, `deleted` or `not found` for
    /// the last one, and saved when any went.
    pub async fn del_base(self, call: Call, path: &'static str, uuids: String) -> Reply {
        if call.method != Method::POST {
            return Reply::Json(StatusCode::OK, failed());
        }
        self.edit(call, move |edit| edit.del_base(path, &uuids))
            .await
    }

    /// `toggleBase()`: each item's `enabled` set to `enabled`, or flipped without one (only
    /// for a single item), and saved when anything changed.
    pub async fn toggle_base(
        self,
        call: Call,
        path: &'static str,
        uuids: String,
        enabled: Option<String>,
    ) -> Reply {
        Self::run(call, move |state, call| {
            if call.method != Method::POST {
                return Ok(failed());
            }
            let uuids: Vec<&str> = uuids.split(',').filter(|uuid| !uuid.is_empty()).collect();
            let mut config = Self::locked(state)?;
            if uuids.len() > 1 && enabled.is_none() {
                return Err(Failure::User {
                    message:
                        "Toggle with a list of items in only supported for explicit actions [0,1]"
                            .into(),
                    title: "Toggle".into(),
                });
            }
            let doc = config.document.clone();
            with_context(call, &doc, |ctx| {
                let mut model = self.load(state, ctx)?;
                let Some(array) = model.get_node_by_reference_mut(path) else {
                    return Ok(failed());
                };
                let mut result = failed();
                let mut changed = false;
                for uuid in &uuids {
                    // `$rootnode->$uuid`: __get() sees an array's own items, not its static
                    // ones (getStaticChildren()), which only iterateItems() lists.
                    let Some(node) = array
                        .child_mut(uuid)
                        .filter(|item| !item.state.is_static)
                        .and_then(|item| item.child_mut("enabled"))
                    else {
                        continue;
                    };
                    changed = true;
                    let current = node.value().to_string();
                    match enabled.as_deref() {
                        Some(wanted @ ("0" | "1")) => {
                            result["result"] =
                                json!(if wanted == "1" { "Enabled" } else { "Disabled" });
                            changed = current != wanted;
                            node.set_value(wanted);
                        }
                        Some(_) => {
                            changed = false;
                            break;
                        }
                        None if current == "1" => {
                            result["result"] = json!("Disabled");
                            node.set_value("0");
                        }
                        None => {
                            result["result"] = json!("Enabled");
                            node.set_value("1");
                        }
                    }
                    result["changed"] = json!(changed);
                }
                if changed {
                    self.save(state, call, &mut config, &model, ctx, (true, None))?;
                }
                Ok(result)
            })
        })
        .await
    }
}

/// `checkAndThrowValueInUse($tokens, $contains, $only_mvc, $exclude_refs, $title)` (26.7.11:
/// a comma-separated list, each token in turn, refused at the first one in use): the places
/// in the config holding a token (text containing it, or text equal to it), each named by
/// the path from its model's root (an MVC item, by uuid) or from the config's root (a legacy
/// section), refused unless `exclude` lists that path, or that path and the item's uuid.
pub fn check_value_in_use(
    doc: &Document,
    catalog: &ferrowall_model::gettext::Catalog,
    tokens: &str,
    contains: bool,
    only_mvc: bool,
    exclude: &[&str],
    title: Option<&str>,
) -> Result<(), Failure> {
    for token in tokens.split(',') {
        check_token_in_use(doc, catalog, token, contains, only_mvc, exclude, title)?;
    }
    Ok(())
}

fn check_token_in_use(
    doc: &Document,
    catalog: &ferrowall_model::gettext::Catalog,
    token: &str,
    contains: bool,
    only_mvc: bool,
    exclude: &[&str],
    title: Option<&str>,
) -> Result<(), Failure> {
    let valid = (1..=255).contains(&token.len())
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if !valid {
        return Err(Failure::User {
            message: catalog.gettext("Invalid input token provided").into(),
            title: catalog.gettext("Invalid token").into(),
        });
    }
    // Each holder's ancestors, root first.
    fn walk<'a>(
        element: &'a ferrowall_model::Element,
        matches: &dyn Fn(&str) -> bool,
        ancestors: &mut Vec<&'a ferrowall_model::Element>,
        found: &mut Vec<Vec<&'a ferrowall_model::Element>>,
    ) {
        let direct: String = element
            .children
            .iter()
            .filter_map(|node| match node {
                ferrowall_model::Node::Text(text) | ferrowall_model::Node::CData(text) => {
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect();
        if !direct.is_empty() && matches(&direct) {
            found.push(ancestors.clone());
        }
        ancestors.push(element);
        for child in element.elements() {
            walk(child, matches, ancestors, found);
        }
        ancestors.pop();
    }
    let matches = |text: &str| {
        if contains {
            text.contains(token)
        } else {
            text == token
        }
    };
    let mut found = Vec::new();
    walk(&doc.root, &matches, &mut Vec::new(), &mut found);
    let mut message = String::new();
    for ancestors in found {
        // `$node->xpath("..")`: the holder's parent refers to the token.
        let Some((referring, above)) = ancestors.split_last() else {
            continue;
        };
        let mut path = vec![referring.name.clone()];
        let mut model_root = None;
        for parent in above.iter().rev() {
            path.push(parent.name.clone());
            if parent.attr("version").is_some() {
                model_root = Some(*parent);
                break;
            }
        }
        path.reverse();
        let is_mvc = model_root.is_some();
        if !is_mvc {
            // A legacy path loses the root element.
            path.remove(0);
        }
        let backref = path.join(".");
        let description = ["description", "descr", "name"]
            .iter()
            .filter_map(|key| referring.child(key).map(ferrowall_model::Element::text))
            .find(|text| !text.is_empty() && text != "0")
            .unwrap_or_default();
        let uuid = referring.attr("uuid").filter(|uuid| !uuid.is_empty());
        // The path, and with the item's uuid (26.7.11), so one exact item can be excluded.
        let excluded = exclude.contains(&backref.as_str())
            || uuid.is_some_and(|uuid| exclude.contains(&format!("{backref}.{uuid}").as_str()));
        let usage = if is_mvc && uuid.is_some() && !excluded {
            Some((
                path[0].clone(),
                format!("{backref}.{}", uuid.unwrap_or_default()),
            ))
        } else if !only_mvc && !excluded {
            Some((referring.name.clone(), backref))
        } else {
            None
        };
        if let Some((module, reference)) = usage {
            message.push_str(&ferrowall_model::sprintf(
                catalog.gettext("%s - %s {%s}"),
                &[&module, &description, &reference],
            ));
            message.push('\n');
        }
    }
    if message.is_empty() {
        return Ok(());
    }
    Err(Failure::User {
        message,
        title: title.map_or_else(
            || catalog.gettext("Item in use by").to_string(),
            str::to_string,
        ),
    })
}

/// `ApiControllerBase::throwReadOnly()`: a user with `user-config-readonly` may not write.
pub(crate) fn throw_read_only(state: &AppState, call: &Call) -> Result<(), Failure> {
    crate::guard::api(state, call)?;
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

/// [`throw_read_only`] for an action outside a model edit: the answer for a read-only user.
pub(crate) fn read_only_refusal(call: &Call) -> Option<Reply> {
    match throw_read_only(&call.state, call) {
        Ok(()) => None,
        Err(Failure::User { message, title }) => Some(Reply::Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            crate::mvc::response::user_exception(&message, &title),
        )),
        Err(Failure::Other(_)) => Some(Reply::Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"errorMessage": call.catalog.gettext("Unexpected error, check log for details")}),
        )),
    }
}

/// `$_SERVER['SCRIPT_NAME']` for an API call: the web server hands every `/api/` request
/// to the one script, so it is the same whatever the endpoint.
const SCRIPT_NAME: &str = "/api/api.php";

/// `microtime(true)`.
fn microtime() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f64())
        .unwrap_or_default()
}
