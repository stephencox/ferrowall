//! `FieldTypes/ModelRelationField.php`: items of other models (or of its own) by uuid,
//! labelled by some of their fields (`display`, through `display_format`), optionally
//! filtered.

use serde_json::Value;

use super::base_list_field::{as_choices, labels, natcasesort, Listed, NOT_IN_LIST};
use super::{setter_flag, setter_text, Context, FieldState, FieldType, Scope};
use crate::php::Pattern;
use crate::validation::Validator;
use crate::{Error, OptionData};

/// One entry of the `Model` setter.
#[derive(Debug, Clone)]
struct Source {
    /// `OPNsense.Auth.User` as a class name.
    class: String,
    /// The dotted path of the items in that model's content.
    items: String,
    display: Vec<String>,
    display_format: String,
    filters: Vec<(String, Pattern)>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct ModelRelationField {
    listed: Listed,
    sources: Vec<Source>,
    sorted: bool,
    /// Each source's options, kept apart until all are known.
    found: Vec<Vec<(String, String)>>,
    /// Sources that list the model being loaded, which waits for its own content.
    own: Vec<usize>,
}

impl Source {
    fn parse(data: &OptionData) -> Result<Option<Source>, Error> {
        let OptionData::Map(entries) = data else {
            return Ok(None);
        };
        let get = |name: &str| {
            entries
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value)
        };
        let (Some(source), Some(items), Some(display)) =
            (get("source"), get("items"), get("display"))
        else {
            return Ok(None);
        };
        let filters = match get("filters") {
            Some(OptionData::Map(filters)) => filters
                .iter()
                .map(|(key, pattern)| {
                    Ok((
                        key.clone(),
                        Pattern::new(setter_text(pattern)).map_err(Error::Model)?,
                    ))
                })
                .collect::<Result<Vec<_>, Error>>()?,
            _ => Vec::new(),
        };
        let format = get("display_format")
            .map(setter_text)
            .filter(|format| !format.is_empty());
        Ok(Some(Source {
            class: setter_text(source).replace('.', "\\"),
            items: setter_text(items).to_string(),
            display: setter_text(display).split(',').map(String::from).collect(),
            display_format: format.unwrap_or("%s").to_string(),
            filters,
        }))
    }

    /// `loadModelOptions()` for this source: each item's label from `display`, unless a
    /// filter rejects a non-empty value.
    fn options(&self, content: &Value) -> Vec<(String, String)> {
        let mut items = content;
        for key in self.items.split('.') {
            match items.get(key) {
                Some(next @ (Value::Object(_) | Value::Array(_))) => items = next,
                _ => return Vec::new(),
            }
        }
        let Value::Object(items) = items else {
            return Vec::new();
        };
        let text = |value: Option<&Value>| match value {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        };
        items
            .iter()
            .filter(|(_, node)| {
                self.filters.iter().all(|(key, pattern)| {
                    let data = text(node.get(key));
                    data.is_empty() || pattern.first_match(&data).is_some()
                })
            })
            .map(|(uuid, node)| {
                let descriptions: Vec<String> = self
                    .display
                    .iter()
                    .map(|key| text(node.get(format!("%{key}")).or_else(|| node.get(key))))
                    .collect();
                (uuid.clone(), vsprintf(&self.display_format, &descriptions))
            })
            .collect()
    }
}

/// `vsprintf()` for the formats relations use: `%s`, `%1$s` and `%%`.
fn vsprintf(format: &str, arguments: &[String]) -> String {
    let mut out = String::new();
    let mut next = 0;
    let mut rest = format;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('%') {
            out.push('%');
            rest = after;
            continue;
        }
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let (index, after) = match rest[digits..].strip_prefix("$s") {
            Some(after) if digits > 0 => (
                rest[..digits]
                    .parse::<usize>()
                    .unwrap_or(1)
                    .saturating_sub(1),
                after,
            ),
            _ => match rest.strip_prefix('s') {
                Some(after) => {
                    next += 1;
                    (next - 1, after)
                }
                None => {
                    out.push('%');
                    continue;
                }
            },
        };
        out.push_str(arguments.get(index).map_or("", String::as_str));
        rest = after;
    }
    out.push_str(rest);
    out
}

impl ModelRelationField {
    /// All sources' options together, a later one winning for the same uuid, sorted by
    /// label unless `Sorted` is set.
    fn combine(&mut self) {
        let mut options = labels(self.found.iter().flatten().cloned());
        if !self.sorted {
            natcasesort(&mut options);
        }
        self.listed.options = as_choices(options);
    }
}

impl FieldType for ModelRelationField {
    fn class(&self) -> &'static str {
        r"OPNsense\Base\FieldTypes\ModelRelationField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(self.clone())
    }

    fn configure(&mut self, setter: &str, data: &OptionData) -> Result<bool, Error> {
        match setter {
            "model" => {
                if let OptionData::Map(entries) = data {
                    let parsed: Result<Vec<Option<Source>>, Error> = entries
                        .iter()
                        .map(|(_, entry)| Source::parse(entry))
                        .collect();
                    self.sources = parsed?.into_iter().flatten().collect();
                }
            }
            "sorted" => self.sorted = setter_flag(data),
            // PHP's option cache; ferrowall works the options out at each load anyway.
            "disablecache" => {}
            _ => return Ok(self.listed.list.configure(setter, data)),
        }
        Ok(true)
    }

    fn post_load(
        &mut self,
        _state: &mut FieldState,
        ctx: &Context,
        scope: Scope,
    ) -> Result<(), Error> {
        self.found = vec![Vec::new(); self.sources.len()];
        self.own.clear();
        for (index, source) in self.sources.iter().enumerate() {
            if source.class.eq_ignore_ascii_case(scope.model) {
                self.own.push(index);
            } else if let Some(content) = ctx.models.node_content(&source.class, ctx)? {
                self.found[index] = source.options(&content);
            }
        }
        self.combine();
        Ok(())
    }

    fn relate_to_own_model(&mut self, content: &Value) -> bool {
        if self.own.is_empty() {
            return false;
        }
        for &index in &self.own {
            self.found[index] = self.sources[index].options(content);
        }
        self.combine();
        true
    }

    /// With `Sorted`, the selected items come first, in the order of the value.
    fn node_data(&self, state: &FieldState, ctx: &Context) -> Value {
        if !self.sorted {
            return self.listed.node_data(state, ctx.catalog);
        }
        let mut ordered = Vec::with_capacity(self.listed.options.len());
        let keys = state
            .value
            .split(',')
            .chain(self.listed.options.iter().map(|(key, _)| key.as_str()));
        for key in keys {
            if ordered
                .iter()
                .any(|(existing, _): &(String, _)| existing == key)
            {
                continue;
            }
            if let Some(option) = self
                .listed
                .options
                .iter()
                .find(|(existing, _)| existing == key)
            {
                ordered.push(option.clone());
            }
        }
        self.listed.list.node_options(state, &ordered, ctx.catalog)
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

#[cfg(test)]
mod tests {
    use super::vsprintf;

    #[test]
    fn display_formats_fill_like_vsprintf() {
        let arguments = ["a".to_string(), "b".to_string()];
        assert_eq!(vsprintf("%s", &arguments), "a");
        assert_eq!(vsprintf("%s - %s", &arguments), "a - b");
        assert_eq!(vsprintf("%2$s (%1$s) 100%%", &arguments), "b (a) 100%");
    }
}
