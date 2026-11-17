//! `Constraints/BaseConstraint.php` and its subclasses: checks that read a field together
//! with its siblings. A field lists them in its `Constraints` setter, each by name, either
//! with a `type` and its options or as a `reference` to a named constraint of a sibling;
//! `BaseField::getConstraintValidators()` builds them when the field is validated.

mod all_or_none_constraint;
mod compared_to_field_constraint;
mod depend_constraint;
mod set_constraint;
mod set_if_constraint;
mod single_select_constraint;
mod unique_constraint;

use std::collections::HashMap;

use crate::fields::Field;
use crate::{php, OptionData};

/// The constraint classes, by the name a `type` option gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    AllOrNone,
    ComparedToField,
    Depend,
    Set,
    SetIf,
    SingleSelect,
    Unique,
}

impl Kind {
    /// The class `OPNsense\Base\Constraints\<type>`. PHP finds a class whose name differs
    /// in case only once that class is loaded, which depends on what ran before; the
    /// exact name is what always resolves.
    fn named(name: &str) -> Option<Kind> {
        Some(match name {
            "AllOrNoneConstraint" => Kind::AllOrNone,
            "ComparedToFieldConstraint" => Kind::ComparedToField,
            "DependConstraint" => Kind::Depend,
            "SetConstraint" => Kind::Set,
            "SetIfConstraint" => Kind::SetIf,
            "SingleSelectConstraint" => Kind::SingleSelect,
            "UniqueConstraint" => Kind::Unique,
            _ => return None,
        })
    }

    fn class(self) -> &'static str {
        match self {
            Kind::AllOrNone => r"OPNsense\Base\Constraints\AllOrNoneConstraint",
            Kind::ComparedToField => r"OPNsense\Base\Constraints\ComparedToFieldConstraint",
            Kind::Depend => r"OPNsense\Base\Constraints\DependConstraint",
            Kind::Set => r"OPNsense\Base\Constraints\SetConstraint",
            Kind::SetIf => r"OPNsense\Base\Constraints\SetIfConstraint",
            Kind::SingleSelect => r"OPNsense\Base\Constraints\SingleSelectConstraint",
            Kind::Unique => r"OPNsense\Base\Constraints\UniqueConstraint",
        }
    }
}

/// One constraint as `getConstraintByName()` builds it: its options, and the field it is
/// bound to (`node`), which is also the field its message is reported on.
#[derive(Debug, Clone)]
pub(crate) struct Constraint<'a> {
    kind: Kind,
    options: &'a [(String, OptionData)],
    /// The field the constraint belongs to.
    pub(crate) node: &'a Field,
    /// The field holding `node` and its siblings.
    parent: &'a Field,
    /// The field holding `parent`: an array when `node` is a field of an array item.
    grandparent: Option<&'a Field>,
}

/// What constraints remember during one validation: the entries of each array, counted
/// once per set of fields, as `UniqueConstraint` caches them.
#[derive(Debug, Default)]
pub(crate) struct Run {
    unique: HashMap<(String, String), unique_constraint::Seen>,
}

impl<'a> Constraint<'a> {
    /// `getConstraintByName($name)` on `node`: the named entry of its `Constraints`, when it
    /// has a `type` naming a constraint class. Anything else is skipped, as PHP skips it.
    pub(crate) fn by_name(
        name: &str,
        node: &'a Field,
        parent: &'a Field,
        grandparent: Option<&'a Field>,
    ) -> Option<Constraint<'a>> {
        let options = entries(node)?
            .iter()
            .find(|(key, _)| key == name)
            .and_then(|(_, entry)| match entry {
                OptionData::Map(options) => Some(options.as_slice()),
                OptionData::Text(_) => None,
            })?;
        let kind = text(options, "type")
            .filter(|kind| !php::empty(kind))
            .and_then(Kind::named)?;
        Some(Constraint {
            kind,
            options,
            node,
            parent,
            grandparent,
        })
    }

    /// `getConstraintValidators()` of `field`: for each named entry of its `Constraints`, a
    /// `reference` (`sibling.name`) to a sibling's constraint, or the entry itself when it
    /// has a `type`. Entries without a name (options written straight under `Constraints`)
    /// are strings to PHP, and count as neither.
    pub(crate) fn of(
        field: &'a Field,
        parent: &'a Field,
        grandparent: Option<&'a Field>,
    ) -> Vec<Constraint<'a>> {
        let Some(entries) = entries(field) else {
            return Vec::new();
        };
        entries
            .iter()
            .filter_map(|(name, entry)| {
                let OptionData::Map(options) = entry else {
                    return None;
                };
                match text(options, "reference").filter(|reference| !php::empty(reference)) {
                    Some(reference) => {
                        let parts: Vec<&str> = reference.split('.').collect();
                        let [tag, name] = parts[..] else {
                            return None;
                        };
                        let sibling = parent.child(tag).filter(|s| !s.state.is_virtual)?;
                        Constraint::by_name(name, sibling, parent, grandparent)
                    }
                    None => Constraint::by_name(name, field, parent, grandparent),
                }
            })
            .collect()
    }

    /// The message when the constraint fails: `ValidationMessage`, or `validation failure`
    /// and the class.
    pub(crate) fn validate(&self, run: &mut Run) -> Option<String> {
        let fails = match self.kind {
            Kind::AllOrNone => all_or_none_constraint::fails(self),
            Kind::ComparedToField => compared_to_field_constraint::fails(self),
            Kind::Depend => depend_constraint::fails(self),
            Kind::Set => set_constraint::fails(self),
            Kind::SetIf => set_if_constraint::fails(self),
            Kind::SingleSelect => single_select_constraint::fails(self),
            Kind::Unique => unique_constraint::fails(self, &mut run.unique),
        };
        fails.then(|| match self.text("ValidationMessage") {
            Some(message) if !php::empty(message) => message.to_string(),
            _ => format!("validation failure {}", self.kind.class()),
        })
    }

    /// `getOption()` of a text option.
    fn text(&self, key: &str) -> Option<&'a str> {
        text(self.options, key)
    }

    /// Whether an option is set and not `empty()`.
    fn is_set(&self, key: &str) -> bool {
        match self.options.iter().find(|(name, _)| name == key) {
            Some((_, OptionData::Text(value))) => !php::empty(value),
            Some((_, OptionData::Map(_))) => true,
            None => false,
        }
    }

    /// `getOptionValueList()`: the values of a list option, such as `addFields`. A list
    /// entry that is itself a list is the string `Array` to PHP.
    fn value_list(&self, key: &str) -> Vec<&'a str> {
        match self.options.iter().find(|(name, _)| name == key) {
            Some((_, OptionData::Map(values))) => values
                .iter()
                .map(|(_, value)| match value {
                    OptionData::Text(value) => value.as_str(),
                    OptionData::Map(_) => "Array",
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The node's own name followed by `addFields`, each once.
    fn with_add_fields(&self) -> Vec<&'a str> {
        unique(std::iter::once(self.node.state.tag.as_str()).chain(self.value_list("addFields")))
    }

    /// `$parentNode->$name`: the node or one of its siblings.
    fn sibling(&self, name: &str) -> Option<&'a Field> {
        self.parent.child(name)
    }
}

fn entries(field: &Field) -> Option<&[(String, OptionData)]> {
    match &field.state.constraints {
        Some(OptionData::Map(entries)) => Some(entries),
        _ => None,
    }
}

fn text<'a>(options: &'a [(String, OptionData)], key: &str) -> Option<&'a str> {
    options
        .iter()
        .find(|(name, _)| name == key)
        .and_then(|(_, value)| match value {
            OptionData::Text(text) => Some(text.as_str()),
            OptionData::Map(_) => None,
        })
}

/// `array_unique()`: the first of each value, in order.
fn unique<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut out: Vec<&str> = Vec::new();
    for name in names {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}
