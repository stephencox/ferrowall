//! `Constraints/SetIfConstraint.php`: an empty node while the sibling `field` is exactly
//! `check` (empty when not given). PHP throws when `field` names no sibling; here the
//! constraint doesn't apply then.

use super::Constraint;
use crate::php;

pub(super) fn fails(constraint: &Constraint) -> bool {
    let check = constraint.text("check").unwrap_or("");
    php::empty(constraint.node.value())
        && constraint
            .sibling(constraint.text("field").unwrap_or(""))
            .is_some_and(|field| field.value() == check)
}
