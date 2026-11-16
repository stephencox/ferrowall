//! `Validators/Regex.php`: the pattern's first match must be the whole value, compared
//! with PHP's `==`.

use crate::php::{self, Pattern};

pub(super) fn validate(pattern: &Pattern, value: &str) -> bool {
    pattern
        .first_match(value)
        .is_some_and(|matched| php::loose_eq(matched, value.as_bytes()))
}
