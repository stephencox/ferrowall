//! `Constraints/ComparedToFieldConstraint.php`: the node compared with the sibling `field`
//! by `operator` (`gt`, `gte`, `lt`, `lte`, `eq` or `neq`), as floats. It doesn't apply
//! while either is empty, or when neither is numeric; an unknown operator always fails.

use super::Constraint;
use crate::php;

pub(super) fn fails(constraint: &Constraint) -> bool {
    let (Some(field), Some(operator)) = (
        constraint.text("field").filter(|field| !php::empty(field)),
        constraint.text("operator").filter(|op| !php::empty(op)),
    ) else {
        return false;
    };
    let ours = constraint.node.value();
    if ours.is_empty() {
        return false;
    }
    let Some(other) = constraint.sibling(field).map(|other| other.value()) else {
        return false;
    };
    if other.is_empty() || (!php::is_numeric(ours) && !php::is_numeric(other)) {
        return false;
    }
    let (ours, other) = (php::floatval(ours), php::floatval(other));
    let fulfilled = match operator {
        "gt" => ours > other,
        "gte" => ours >= other,
        "lt" => ours < other,
        "lte" => ours <= other,
        "eq" => ours == other,
        "neq" => ours != other,
        _ => false,
    };
    !fulfilled
}
