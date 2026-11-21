//! `models/OPNsense/Firewall`: the model code of the aliases, categories and groups that
//! reads and rewrites the rules referring to them, the Filter and DNat models' own checks,
//! and `Util`'s checks.

pub mod alias;
pub mod category;
pub mod dnat;
pub mod dynamic_aliases;
pub mod filter;
pub mod group;
pub mod util;

use crate::Element;

/// The items at `path` (`['filter', 'rule']`) as SimpleXML iterates `$config->filter->rule`:
/// every element of the last name under the first element of each name before it.
pub(crate) fn children_at<'a>(root: &'a Element, path: &[&str]) -> Vec<&'a Element> {
    let Some((last, parents)) = path.split_last() else {
        return Vec::new();
    };
    parents
        .iter()
        .try_fold(root, |element, name| element.child(name))
        .map(|parent| {
            parent
                .elements()
                .filter(|element| element.name == *last)
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn children_at_mut<'a>(root: &'a mut Element, path: &[&str]) -> Vec<&'a mut Element> {
    let Some((last, parents)) = path.split_last() else {
        return Vec::new();
    };
    parents
        .iter()
        .try_fold(root, |element, name| element.child_mut(name))
        .map(|parent| {
            parent
                .elements_mut()
                .filter(|element| element.name == *last)
                .collect()
        })
        .unwrap_or_default()
}

/// `(string)$node->$name`.
pub(crate) fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// `!empty($node->$name)` on SimpleXML: the element exists and has text, children or
/// attributes.
pub(crate) fn present(element: Option<&Element>) -> bool {
    element.is_some_and(|element| {
        !element.text().is_empty()
            || element.elements().next().is_some()
            || !element.attributes.is_empty()
    })
}
