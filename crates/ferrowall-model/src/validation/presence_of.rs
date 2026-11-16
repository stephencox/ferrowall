//! `Validators/PresenceOf.php`: the value must not be empty.

pub(super) fn validate(value: &str) -> bool {
    !value.is_empty()
}
