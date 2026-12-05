//! Field validation, as `OPNsense\Base\Validation` runs it: every validator and constraint
//! of every field, grouped by the field it reports on, each appending its messages.

mod callback_validator;
mod integer_validator;
mod min_max_validator;
mod numericality;
mod presence_of;
mod regex;
pub(crate) mod url;

use crate::constraints::{Constraint, Run};
use crate::php::Pattern;

/// One validation message, for the field at `field` (a model reference such as
/// `rules.rule.<uuid>.name`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub field: String,
    pub message: String,
}

/// One validator, with the options its PHP class is constructed with.
#[derive(Debug, Clone)]
pub enum Validator {
    PresenceOf {
        message: String,
    },
    Regex {
        message: String,
        pattern: Pattern,
    },
    MinMax {
        message: String,
        min: String,
        max: String,
    },
    Numericality {
        message: String,
    },
    Integer {
        message: String,
    },
    Url {
        message: String,
    },
    /// A `CallbackValidator`. The callback only ever reads the field's own value, so its
    /// messages are worked out when the field builds its validators.
    Callback {
        messages: Vec<String>,
    },
}

impl Validator {
    /// The messages for `value`; empty when it validates.
    fn check(&self, value: &str) -> Vec<String> {
        let failed = |message: &String, ok: bool| {
            if ok {
                Vec::new()
            } else {
                vec![message.clone()]
            }
        };
        match self {
            Validator::PresenceOf { message } => failed(message, presence_of::validate(value)),
            Validator::Regex { message, pattern } => {
                failed(message, regex::validate(pattern, value))
            }
            Validator::MinMax { message, min, max } => {
                failed(message, min_max_validator::validate(value, min, max))
            }
            Validator::Numericality { message } => failed(message, numericality::validate(value)),
            Validator::Integer { message } => failed(message, integer_validator::validate(value)),
            Validator::Url { message } => failed(message, url::validate(value)),
            Validator::Callback { messages } => callback_validator::validate(messages),
        }
    }
}

/// One check `performValidation()` adds: a validator on a field's value, or a constraint,
/// which reads the fields it is bound to.
#[derive(Debug)]
pub(crate) enum Check<'a> {
    Value(Validator, &'a str),
    Constraint(Constraint<'a>),
}

/// `Validation::validate()`: the checks grouped by the field they report on, the fields in
/// the order each first got a check, and each field's checks in the order they were added.
pub(crate) fn run(checks: Vec<(&str, Check)>) -> Vec<Message> {
    let mut fields: Vec<(&str, Vec<Check>)> = Vec::new();
    for (field, check) in checks {
        match fields.iter_mut().find(|(existing, _)| *existing == field) {
            Some((_, list)) => list.push(check),
            None => fields.push((field, vec![check])),
        }
    }
    let mut constraints = Run::default();
    let mut out = Vec::new();
    for (field, checks) in fields {
        for check in checks {
            let messages = match check {
                Check::Value(validator, value) => validator.check(value),
                Check::Constraint(constraint) => {
                    constraint.validate(&mut constraints).into_iter().collect()
                }
            };
            out.extend(messages.into_iter().map(|message| Message {
                field: field.to_string(),
                message,
            }));
        }
    }
    out
}
