//! `Firewall/FieldTypes/FilterRuleField.php` and `SourceNatRuleField.php`: the rule arrays.
//! When loading ends each rule gets its `sort_order` and `prio_group` (volatile, for the
//! grids): a filter rule's priority from `getPriority()`, every NAT rule's 400000. The
//! containers' `serialize()`, which only the pf rule writer reads, isn't here.

use serde_json::Value;

use super::super::{Context, Field, FieldType};
use crate::{php, Element, Error};

/// `sprintf("%d.0%06d", $priority, (string)$node->sequence)`.
fn sort_order(priority: i64, sequence: &str) -> String {
    format!("{priority}.0{:06}", php::intval(sequence))
}

fn set(item: &mut Field, tag: &str, value: &str) {
    if let Some(field) = item.child_mut(tag) {
        field.set_value(value);
    }
}

fn value(item: &Field, tag: &str) -> String {
    item.child(tag).map(Field::display).unwrap_or_default()
}

/// Each interface group's sequence, by name, from the groups that have one
/// (`(new Group())->ifgroupentry`).
fn group_sequences(ctx: &Context) -> Vec<(String, i64)> {
    let content = ctx
        .models
        .node_content(r"OPNsense\Firewall\Group", ctx)
        .ok()
        .flatten()
        .unwrap_or(Value::Null);
    let text = |entry: &Value, key: &str| match entry.get(key) {
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    };
    content
        .get("ifgroupentry")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(_, entry)| {
            let sequence = text(entry, "sequence");
            (!sequence.is_empty()).then(|| (text(entry, "ifname"), php::intval(&sequence)))
        })
        .collect()
}

/// `FilterRuleContainerField::getPriority()`: 600000 for a rule pf never applies (its
/// interfaces, or its received-on interfaces, name none that exists), floating (several
/// interfaces, none, or one inverted) 200000, a group 300000 plus its sequence, an
/// interface 400000.
fn priority(rule: &Field, ctx: &Context, groups: &mut Option<Vec<(String, i64)>>) -> i64 {
    let configured = ctx.document.root.child("interfaces");
    let interface = value(rule, "interface");
    let interfaces: Vec<&str> = interface
        .split(',')
        .filter(|name| !name.is_empty())
        .collect();
    let received_on = value(rule, "received-on");
    let received: Vec<&str> = received_on
        .split(',')
        .filter(|name| !name.is_empty())
        .collect();
    for set in [&interfaces, &received] {
        let exists = |name: &&str| configured.is_some_and(|all| all.child(name).is_some());
        if !set.is_empty() && !set.iter().any(exists) {
            return 600_000;
        }
    }
    if interfaces.len() != 1 || !php::empty(&value(rule, "interfacenot")) {
        return 200_000;
    }
    let is_group = ctx
        .document
        .root
        .child("interfaces")
        .and_then(|all| all.child(interfaces[0]))
        .and_then(|node| node.child("type"))
        .is_some_and(|kind| Element::text(kind) == "group");
    if is_group {
        let sequences = groups.get_or_insert_with(|| group_sequences(ctx));
        let sequence = sequences
            .iter()
            .rev()
            .find(|(name, _)| name == interfaces[0])
            .map_or(0, |(_, sequence)| *sequence);
        return 300_000 + sequence;
    }
    400_000
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct FilterRuleField;

impl FieldType for FilterRuleField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\FilterRuleField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn is_container(&self) -> bool {
        true
    }

    fn is_array(&self) -> bool {
        true
    }

    fn post_load_items(
        &mut self,
        items: &mut Vec<(String, Field)>,
        ctx: &Context,
    ) -> Result<(), Error> {
        let mut groups = None;
        for (_, rule) in items.iter_mut() {
            let priority = priority(rule, ctx, &mut groups);
            let order = sort_order(priority, &value(rule, "sequence"));
            set(rule, "sort_order", &order);
            set(rule, "prio_group", &priority.to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct SourceNatRuleField;

impl FieldType for SourceNatRuleField {
    fn class(&self) -> &'static str {
        r"OPNsense\Firewall\FieldTypes\SourceNatRuleField"
    }

    fn clone_box(&self) -> Box<dyn FieldType> {
        Box::new(*self)
    }

    fn is_container(&self) -> bool {
        true
    }

    fn is_array(&self) -> bool {
        true
    }

    /// `getPriority()` (26.7.10): 600000 when the rule names interfaces and none of them
    /// exists (pf never applies it), else 400000.
    fn post_load_items(
        &mut self,
        items: &mut Vec<(String, Field)>,
        ctx: &Context,
    ) -> Result<(), Error> {
        let configured = ctx.document.root.child("interfaces");
        for (_, rule) in items.iter_mut() {
            let interface = value(rule, "interface");
            let named: Vec<&str> = interface
                .split(',')
                .filter(|name| !name.is_empty())
                .collect();
            let exists = named
                .iter()
                .any(|name| configured.is_some_and(|all| all.child(name).is_some()));
            let priority = if !named.is_empty() && !exists {
                600_000
            } else {
                400_000
            };
            let order = sort_order(priority, &value(rule, "sequence"));
            set(rule, "sort_order", &order);
            set(rule, "prio_group", &priority.to_string());
        }
        Ok(())
    }
}
