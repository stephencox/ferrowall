//! `Validators/MinMaxValidator.php`: a numeric value within `[min, max]`, compared as PHP
//! compares numeric strings.

use crate::php::numeric_value;

pub(super) fn validate(value: &str, min: &str, max: &str) -> bool {
    match (numeric_value(value), numeric_value(min), numeric_value(max)) {
        (Some(value), Some(min), Some(max)) => value >= min && value <= max,
        _ => false,
    }
}
