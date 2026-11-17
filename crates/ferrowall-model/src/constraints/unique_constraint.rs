//! `Constraints/UniqueConstraint.php`: no other item of the array holds the same value in
//! the node and its `addFields` (compared in ASCII lower case with `caseInsensitive` `Y`).
//! It only applies to a field of an array item, and not to an empty field unless the field
//! is required.
//!
//! PHP counts each array's entries once per validation, in a cache keyed by the field
//! names only, so two arrays checked on the same names would share counts; no core model
//! does that. Here the counts are kept per array.

use std::collections::HashMap;

use super::Constraint;
use crate::fields::Field;
use crate::php;

/// How many items hold each value.
pub(crate) type Seen = HashMap<String, usize>;

const SEPARATOR: &str = "\n\0";

pub(super) fn fails(constraint: &Constraint, cache: &mut HashMap<(String, String), Seen>) -> bool {
    let node = constraint.node;
    if !node.state.required && php::empty(node.value()) {
        return false;
    }
    // Only a field of an array item: its parent an item, the item's parent the array.
    let Some(array) = constraint
        .grandparent
        .filter(|array| array.is_array() && !constraint.parent.is_array())
    else {
        return false;
    };
    let mut fields = constraint.with_add_fields();
    // asort(): stable, by PHP's comparison.
    fields.sort_by(|a, b| php::compare_keys(a, b));
    let insensitive = constraint.text("caseInsensitive") == Some("Y");
    let key = |item: &Field| {
        let mut key = String::new();
        for name in &fields {
            key.push_str(SEPARATOR);
            // Concatenation reads a field through __toString(), not getValue().
            key.push_str(&item.child(name).map(Field::display).unwrap_or_default());
        }
        if insensitive {
            key.make_ascii_lowercase();
        }
        key
    };
    let seen = cache
        .entry((array.state.reference.clone(), fields.join("|")))
        .or_insert_with(|| {
            let mut seen = Seen::new();
            for (_, item) in array.items() {
                *seen.entry(key(item)).or_default() += 1;
            }
            seen
        });
    seen.get(&key(constraint.parent)).copied().unwrap_or(0) > 1
}
