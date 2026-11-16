//! `Validators/Numericality.php`: digits with `,` or `.` as thousands and decimal
//! separators. PCRE's `$` also matches before a final newline, hence `\n?\z`.

use std::sync::LazyLock;

static NUMBER: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(^-?[0-9,]+(\.[0-9]+)?\n?\z)|(^-?[0-9.]+(,[0-9]+)?\n?\z)")
        .expect("the pattern is valid")
});

pub(super) fn validate(value: &str) -> bool {
    NUMBER.is_match(value)
}
