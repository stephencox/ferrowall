//! `Constraints/AllOrNoneConstraint.php`: the node and its `addFields` are all filled in, or
//! all empty. A field that doesn't exist counts as empty.

use super::Constraint;
use crate::php;

pub(super) fn fails(constraint: &Constraint) -> bool {
    let (empty, filled): (Vec<_>, Vec<_>) =
        constraint.with_add_fields().into_iter().partition(|name| {
            constraint
                .sibling(name)
                .is_none_or(|f| php::empty(f.value()))
        });
    !empty.is_empty() && !filled.is_empty()
}
