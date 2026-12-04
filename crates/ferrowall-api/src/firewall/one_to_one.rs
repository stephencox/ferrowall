//! `controllers/OPNsense/Firewall/Api/OneToOneController.php`: the One-to-One NAT rules, a list (by category,
//! with each row's colours and its networks' details), the edit dialog's actions, the log flag, moves, the
//! CSV export and import, and the base's lists and Apply.

use super::filter_base::{self, RuleSet, FILTER};
use super::param;
use crate::mvc::router::Endpoints;

const RULES: RuleSet = RuleSet {
    controller: FILTER,
    path: "onetoone.rule",
    categories: Some("onetoone.rule"),
};

/// The fields a row gets `alias_meta_` details for.
const META: &[&str] = &["source_net", "destination_net"];

pub(super) fn routes(api: &mut Endpoints) {
    // ApiMutableModelControllerBase's getAction() and setAction().
    api.route("firewall", "one_to_one", "get", |call| {
        Box::pin(RULES.controller.get(call))
    });
    api.route("firewall", "one_to_one", "set", |call| {
        Box::pin(RULES.controller.set(call))
    });
    api.route("firewall", "one_to_one", "search_rule", |call| {
        Box::pin(RULES.search(call, META))
    });
    api.route("firewall", "one_to_one", "get_rule", |call| {
        let uuid = param(&call, 0);
        Box::pin(RULES.get(call, uuid))
    });
    api.route("firewall", "one_to_one", "set_rule", |call| {
        let uuid = param(&call, 0);
        Box::pin(
            RULES
                .controller
                .set_base(call, "rule", "onetoone.rule", uuid),
        )
    });
    api.route("firewall", "one_to_one", "add_rule", |call| {
        Box::pin(RULES.controller.add_base(call, "rule", "onetoone.rule"))
    });
    api.route("firewall", "one_to_one", "del_rule", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        Box::pin(RULES.controller.del_base(call, "onetoone.rule", uuid))
    });
    api.route("firewall", "one_to_one", "toggle_rule", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        let enabled = param(&call, 1);
        Box::pin(
            RULES
                .controller
                .toggle_base(call, "onetoone.rule", uuid, enabled),
        )
    });
    api.route("firewall", "one_to_one", "move_rule_before", |call| {
        let selected = param(&call, 0).unwrap_or_default();
        let target = param(&call, 1).unwrap_or_default();
        Box::pin(RULES.move_before(call, selected, target, None))
    });
    api.route("firewall", "one_to_one", "toggle_rule_log", |call| {
        let uuid = param(&call, 0).unwrap_or_default();
        let log = param(&call, 1).unwrap_or_default();
        Box::pin(RULES.toggle_log(call, uuid, log))
    });
    api.route("firewall", "one_to_one", "download_rules", |call| {
        Box::pin(RULES.download(call, &[], &[]))
    });
    api.route("firewall", "one_to_one", "upload_rules", |call| {
        Box::pin(RULES.upload(call, &[], &[]))
    });
    api.route("firewall", "one_to_one", "list_categories", |call| {
        Box::pin(RULES.list_categories(call))
    });
    api.route(
        "firewall",
        "one_to_one",
        "list_network_select_options",
        |call| Box::pin(filter_base::network_options(call)),
    );
    api.route(
        "firewall",
        "one_to_one",
        "list_port_select_options",
        |call| Box::pin(filter_base::port_options(call)),
    );
    api.route("firewall", "one_to_one", "apply", |call| {
        Box::pin(filter_base::apply(call))
    });
}
