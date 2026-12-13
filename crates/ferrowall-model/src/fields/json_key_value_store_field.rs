//! `FieldTypes/JsonKeyValueStoreField.php`: options from a JSON object, which a configd
//! action prints (`ConfigdPopulateAct`) or a file holds (`SourceFile`, optionally named
//! after a sibling field's value). With both, the file caches the action's answer for
//! `ConfigdPopulateTTL` seconds, written as PHP writes it.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

use super::base_list_field::{BaseList, Choice, Listed, NOT_IN_LIST};
use super::{setter_flag, setter_text, Context, FieldState, FieldType, Scope};
use crate::gettext::Catalog;
use crate::validation::Validator;
use crate::{php, Error, OptionData};

#[derive(Debug, Clone)]
pub(super) struct JsonKeyValueStoreField {
    listed: Listed,
    source_field: String,
    source_file: String,
    select_all: bool,
    populate_act: String,
    populate_ttl: u64,
    sort_by_value: bool,
}

impl Default for JsonKeyValueStoreField {
    fn default() -> JsonKeyValueStoreField {
        JsonKeyValueStoreField {
            listed: Listed::default(),
            source_field: String::new(),
            source_file: String::new(),
            select_all: false,
            populate_act: String::new(),
            populate_ttl: 3600,
            sort_by_value: false,
        }
    }
}

impl JsonKeyValueStoreField {
    /// The JSON the options come from, or `None` when there is none to read.
    fn data(&self, ctx: &Context, siblings: &[(String, String)]) -> Result<Option<Value>, Error> {
        let source_value = siblings
            .iter()
            .find(|(name, _)| *name == self.source_field)
            .map(|(_, value)| {
                Path::new(value)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        let source_file = match (&source_value, self.source_file.is_empty()) {
            (Some(value), false) if !value.is_empty() => self.source_file.replacen("%s", value, 1),
            _ => self.source_file.clone(),
        };
        let parse = |text: &str| serde_json::from_str::<Value>(text).ok();
        if !self.populate_act.is_empty() {
            if source_file.is_empty() {
                return Ok(parse(&ctx.backend.configd_run(&self.populate_act)?));
            }
            self.refresh(&source_file, ctx)?;
            return Ok(std::fs::read_to_string(&source_file)
                .ok()
                .as_deref()
                .and_then(parse));
        }
        if !source_file.is_empty() && Path::new(&source_file).is_file() {
            return Ok(std::fs::read_to_string(&source_file)
                .ok()
                .as_deref()
                .and_then(parse));
        }
        Ok(None)
    }

    /// Asks configd again when the cache file is empty or older than the TTL, holding an
    /// exclusive lock on it meanwhile, and keeps the answer when it is JSON.
    fn refresh(&self, path: &str, ctx: &Context) -> Result<(), Error> {
        let mut file: File = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        file.lock()?;
        let metadata = file.metadata()?;
        let modified = if metadata.len() == 0 {
            0
        } else {
            metadata
                .modified()?
                .duration_since(UNIX_EPOCH)
                .map_or(0, |time| time.as_secs())
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_secs());
        if now.saturating_sub(modified) > self.populate_ttl {
            let response = ctx.backend.configd_run(&self.populate_act);
            if let Ok(response) = &response {
                if !response.is_empty() && serde_json::from_str::<Value>(response).is_ok() {
                    file.seek(SeekFrom::Start(0))?;
                    file.set_len(0)?;
                    file.write_all(response.as_bytes())?;
                    file.flush()?;
                }
            }
            file.unlock()?;
            response?;
        } else {
            let mut ignored = String::new();
            file.read_to_string(&mut ignored)?;
            file.unlock()?;
        }
        Ok(())
    }
}

/// The options of a decoded JSON object or list: a scalar is a label, a nested object an
/// option group, named by its translated key. `$data != null` is false for an empty array,
/// which leaves no options.
fn options(data: Value, catalog: &Catalog) -> Vec<(String, Choice)> {
    let entries: Vec<(String, Value)> = match data {
        Value::Object(map) => map.into_iter().collect(),
        Value::Array(items) => items
            .into_iter()
            .enumerate()
            .map(|(index, item)| (index.to_string(), item))
            .collect(),
        _ => Vec::new(),
    };
    let mut options: Vec<(String, Choice)> = Vec::new();
    let mut set = |key: String, choice: Choice| match options
        .iter_mut()
        .find(|(existing, _)| *existing == key)
    {
        Some(entry) => entry.1 = choice,
        None => options.push((key, choice)),
    };
    for (key, value) in entries {
        let group: Vec<(String, Value)> = match value {
            Value::Object(map) => map.into_iter().collect(),
            Value::Array(items) => items
                .into_iter()
                .enumerate()
                .map(|(index, item)| (index.to_string(), item))
                .collect(),
            scalar => {
                let mut entry = Map::new();
                entry.insert("value".into(), scalar);
                set(key, Choice::Entry(entry));
                continue;
            }
        };
        for (subkey, subvalue) in group {
            let mut entry = Map::new();
            entry.insert(
                "optgroup".into(),
                Value::String(catalog.gettext(&key).to_string()),
            );
            entry.insert("value".into(), subvalue);
            set(subkey, Choice::Entry(entry));
        }
    }
    options
}

impl FieldType for JsonKeyValueStoreField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\JsonKeyValueStoreField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        let text = setter_text(data);
        match setter {
            "sourcefield" => self.source_field = text.to_string(),
            "sourcefile" => self.source_file = text.to_string(),
            "selectall" => self.select_all = setter_flag(data),
            "configdpopulateact" => self.populate_act = text.to_string(),
            "configdpopulatettl" => {
                if let Some(php::Number::Int(seconds)) = php::numeric_value(text) {
                    self.populate_ttl = u64::try_from(seconds).unwrap_or(0);
                }
            }
            "sortbyvalue" => self.sort_by_value = setter_flag(data),
            _ => return Ok(self.listed.list.configure(setter, data)),
        }
        Ok(true)
    }

    /// The action alone; with a `SourceFile` it is asked only when the file is stale.
    fn populate_actions(&self) -> Vec<&str> {
        if self.populate_act.is_empty() || !self.source_file.is_empty() {
            return Vec::new();
        }
        vec![self.populate_act.as_str()]
    }

    fn post_load(
        &mut self,
        state: &mut FieldState,
        ctx: &Context,
        scope: Scope,
    ) -> Result<(), Error> {
        let Some(data) = self.data(ctx, scope.siblings)? else {
            return Ok(());
        };
        let options = options(data, ctx.catalog);
        if options.is_empty() {
            return Ok(());
        }
        self.listed.options = options;
        if self.select_all && state.value.is_empty() {
            let keys: Vec<&str> = self
                .listed
                .options
                .iter()
                .map(|(key, _)| key.as_str())
                .collect();
            state.value = keys.join(",");
        }
        Ok(())
    }

    /// `getNodeData()` sorts the options first: by label with `SortByValue`, by key otherwise.
    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        let mut sorted = self.listed.options.clone();
        if self.sort_by_value {
            sorted.sort_by(|(_, a), (_, b)| {
                let label = |choice: &Choice| BaseList::description_of(choice);
                php::strnatcasecmp(&label(a), &label(b))
            });
        } else {
            sorted.sort_by(|(a, _), (b, _)| php::compare_keys(a, b));
        }
        self.listed.list.node_options(state, &sorted, ctx.catalog)
    }

    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        self.listed.description(state)
    }

    fn default_message(&self) -> &'static str {
        NOT_IN_LIST
    }

    fn validators(&self, state: &FieldState, ctx: &Context) -> Vec<Validator> {
        self.listed
            .validators(state, ctx.catalog.gettext(self.default_message()))
    }
}
