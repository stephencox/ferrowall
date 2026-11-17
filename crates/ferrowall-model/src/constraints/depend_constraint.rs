//! `Constraints/DependConstraint.php`: an empty node while any of its `addFields` is
//! filled in.

use super::{unique, Constraint};
use crate::php;

pub(super) fn fails(constraint: &Constraint) -> bool {
    php::empty(constraint.node.value())
        && unique(constraint.value_list("addFields"))
            .into_iter()
            .any(|name| {
                constraint
                    .sibling(name)
                    .is_some_and(|f| !php::empty(f.value()))
            })
}
