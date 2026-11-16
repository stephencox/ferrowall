//! `Validators/IntegerValidator.php`: `filter_var($value, FILTER_VALIDATE_INT)`.

pub(super) fn validate(value: &str) -> bool {
    crate::php::filter_int(value)
}
