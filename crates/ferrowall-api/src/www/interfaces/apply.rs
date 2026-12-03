//! The page's Apply: when the interfaces are dirty, configd's `interface legacy apply`
//! (26.7.10's apply_legacy_if_changes.php: each pending interface reset and configured from
//! what ran before, the filter, the web GUI), which also clears the marker and the pending
//! file. When nothing
//! is pending the page means to say "You have already applied your settings!", but appends
//! it to a misspelt `$intput_errors` (upstream-php-bugs #10), so it only redirects; ferrowall
//! does the same. A failed step leaves the marker and the file for another try.

use serde_json::json;

use super::location;
use crate::www::legacy::{Saved, Step, Visit};
use crate::www::legacy_util::is_subsystem_dirty;

pub(super) fn apply(visit: &Visit, name: &str) -> Saved {
    let steps = if is_subsystem_dirty(visit.state.system.php_tmp_dir(), "interfaces") {
        vec![Step::configd("interface legacy apply", &[])]
    } else {
        Vec::new()
    };
    Saved::Page {
        answer: json!({ "result": "saved", "location": location(visit, name) }),
        write: None,
        steps,
    }
}
