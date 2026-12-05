//! `models/OPNsense/IDS/IDS.php`'s own methods: the rule adjustments (`rules.rule`, by sid)
//! that overlay the installed rules' enabled state and action, and the rulesets' file nodes.
//! The model has no `performValidation()` of its own.
//!
//! PHP keeps the adjustments in a list keyed by sid, filled once (the last item with a sid
//! winning); here the items are searched each time, the last match winning the same way.

use serde_json::{json, Map, Value};

use crate::fields::Context;
use crate::{Error, Field, Model};

pub const CLASS: &str = r"OPNsense\IDS\IDS";

/// `array_key_exists($sid, $this->sid_list)`'s item: the last adjustment with this sid.
fn adjustment<'a>(model: &'a Model, sid: &str) -> Option<&'a Field> {
    model
        .get_node_by_reference("rules.rule")?
        .items()
        .filter(|(_, rule)| rule.child("sid").is_some_and(|field| field.value() == sid))
        .last()
        .map(|(_, rule)| rule)
}

/// `!empty($sid)`.
fn given(sid: &str) -> bool {
    !sid.is_empty() && sid != "0"
}

/// `$this->action_list`: the template item's action options (`getNodeData()`).
fn action_list(model: &Model, ctx: &Context) -> Map<String, Value> {
    model
        .get_node_by_reference("rules.rule")
        .and_then(Field::template_copy)
        .and_then(|template| template.child("action").map(|action| action.node_data(ctx)))
        .and_then(|data| match data {
            Value::Object(options) => Some(options),
            _ => None,
        })
        .unwrap_or_default()
}

/// `getRuleStatus($sid, $default)`: the adjustment's `enabled` ("1" or "0"), or `default`.
pub fn rule_status(model: &Model, sid: &str, default: Value) -> Value {
    match adjustment(model, sid).filter(|_| given(sid)) {
        Some(rule) => json!(rule.child("enabled").map(Field::value).unwrap_or_default()),
        None => default,
    }
}

/// `getRuleAction($sid, $default, $response_plain)`: the adjustment's action options, or
/// its label (`plain`); without one, the options with `default` selected (when it is one),
/// or `default`'s label (or `default` itself, when it isn't one).
pub fn rule_action(model: &Model, ctx: &Context, sid: &str, default: &str, plain: bool) -> Value {
    let options = action_list(model, ctx);
    let label = |key: &str| {
        options
            .get(key)
            .and_then(|option| option.get("value"))
            .cloned()
    };
    if let Some(rule) = adjustment(model, sid).filter(|_| given(sid)) {
        let action = rule.child("action");
        if !plain {
            return action
                .map(|field| field.node_data(ctx))
                .unwrap_or(Value::Null);
        }
        let act = action.map(Field::value).unwrap_or_default();
        return label(act).unwrap_or_else(|| json!(act));
    }
    if plain {
        return label(default).unwrap_or_else(|| json!(default));
    }
    let mut types = options.clone();
    if types.contains_key(default) {
        for (key, option) in &mut types {
            if let Value::Object(option) = option {
                option.insert("selected".into(), json!(i32::from(key == default)));
            }
        }
    }
    Value::Object(types)
}

/// `getRule($sid)`: the adjustment, added (with this sid) when there is none.
fn rule_mut<'a>(model: &'a mut Model, sid: &str) -> Result<&'a mut Field, Error> {
    let found = adjustment(model, sid).and_then(|rule| rule.attribute("uuid").map(String::from));
    let rules = model
        .get_node_by_reference_mut("rules.rule")
        .ok_or_else(|| Error::Model("no rules.rule".into()))?;
    let uuid = match found {
        Some(uuid) => uuid,
        None => {
            let rule = rules.add(None)?;
            if let Some(field) = rule.child_mut("sid") {
                field.set_value(sid);
            }
            rule.attribute("uuid").unwrap_or_default().to_string()
        }
    };
    rules
        .find_mut(&uuid)
        .ok_or_else(|| Error::Model(format!("no rules.rule.{uuid}")))
}

fn set(model: &mut Model, sid: &str, tag: &str, value: &str) -> Result<(), Error> {
    if let Some(field) = rule_mut(model, sid)?.child_mut(tag) {
        field.set_value(value);
    }
    Ok(())
}

/// `enableRule($sid)`.
pub fn enable_rule(model: &mut Model, sid: &str) -> Result<(), Error> {
    set(model, sid, "enabled", "1")
}

/// `disableRule($sid)`.
pub fn disable_rule(model: &mut Model, sid: &str) -> Result<(), Error> {
    set(model, sid, "enabled", "0")
}

/// `setAction($sid, $action)`.
pub fn set_action(model: &mut Model, sid: &str, action: &str) -> Result<(), Error> {
    set(model, sid, "action", action)
}

/// `getFileNode($filename)`: the ruleset's file node (`==` against each filename), added
/// when there is none; its reference.
pub fn file_node(model: &mut Model, filename: &str) -> Result<String, Error> {
    let files = model
        .get_node_by_reference_mut("files.file")
        .ok_or_else(|| Error::Model("no files.file".into()))?;
    let known = files.items().find(|(_, file)| {
        file.child("filename").is_some_and(|field| {
            crate::php::loose_eq(filename.as_bytes(), field.value().as_bytes())
        })
    });
    if let Some((uuid, _)) = known {
        return Ok(format!("files.file.{uuid}"));
    }
    let node = files.add(None)?;
    if let Some(field) = node.child_mut("filename") {
        field.set_value(filename);
    }
    let uuid = node.attribute("uuid").unwrap_or_default().to_string();
    Ok(format!("files.file.{uuid}"))
}

/// `$this->rules->rule->queryRuleInfo()` and a reload: each adjustment's volatile `msg` and
/// `source` from configd's `ids list rules` (`{sid: {msg, source}}`), empty for a sid that
/// isn't installed.
pub fn query_rule_info(model: &mut Model, ctx: &Context) -> Result<(), Error> {
    let answer = ctx.backend.configd_run("ids list rules")?;
    let rules = match serde_json::from_str::<Value>(&answer) {
        Ok(Value::Object(rules)) => rules,
        _ => Map::new(),
    };
    let Some(items) = model.get_node_by_reference_mut("rules.rule") else {
        return Ok(());
    };
    for item in items.items_mut() {
        let sid = item
            .child("sid")
            .map(|field| field.value().to_string())
            .unwrap_or_default();
        let rule = rules.get(&sid);
        for tag in ["msg", "source"] {
            let text = match rule.and_then(|rule| rule.get(tag)) {
                Some(Value::String(text)) => text.clone(),
                Some(Value::Null) | None => String::new(),
                Some(other) => other.to_string(),
            };
            if let Some(field) = item.child_mut(tag) {
                field.set_value(&text);
            }
        }
    }
    Ok(())
}
