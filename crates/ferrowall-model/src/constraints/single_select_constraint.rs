//! `Constraints/SingleSelectConstraint.php`: at most one of the node and its `addFields`
//! filled in, and with `isRequired` (any value but empty and `0`, so `N` too) exactly one.

use super::Constraint;
use crate::php;

pub(super) fn fails(constraint: &Constraint) -> bool {
    let filled = constraint
        .with_add_fields()
        .into_iter()
        .filter(|name| {
            constraint
                .sibling(name)
                .is_some_and(|f| !php::empty(f.value()))
        })
        .count();
    filled > 1 || (filled == 0 && constraint.is_set("isRequired"))
}
