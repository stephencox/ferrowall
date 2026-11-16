//! Field validation, as `OPNsense\Base\Validation` runs it: every validator of every field,
//! in the order the fields and their validators were added, each appending its messages.

mod callback_validator;
mod integer_validator;
mod min_max_validator;
mod numericality;
mod presence_of;
mod regex;
mod url;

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

/// `Validation::validate()`: runs each `(field, validators, value)` in order.
pub fn run(fields: &[(String, Vec<Validator>, String)]) -> Vec<Message> {
    let mut out = Vec::new();
    for (field, validators, value) in fields {
        for validator in validators {
            out.extend(validator.check(value).into_iter().map(|message| Message {
                field: field.clone(),
                message,
            }));
        }
    }
    out
}
