//! `Constraints/SetConstraint.php`: a node without a value while any of its `addFields` has
//! one. Unlike `DependConstraint`, `0` is a value.

use super::{unique, Constraint};

pub(super) fn fails(constraint: &Constraint) -> bool {
    constraint.node.value().is_empty()
        && unique(constraint.value_list("addFields"))
            .into_iter()
            .any(|name| {
                constraint
                    .sibling(name)
                    .is_some_and(|f| !f.value().is_empty())
            })
}
