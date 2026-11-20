//! System: Routes: Configuration (`Routes/Api/RoutesController.php`, `GatewayController.php`),
//! against the stock API's sequence recorded on the throwaway VM (`routes_`): a gateway, then
//! routes through it added, moved, toggled and deleted.

use crate::lab::lab_with;

#[tokio::test]
async fn the_routes_controller_answers_like_php_in_sequence() {
    let lab = lab_with(&[]);
    let checked = crate::lab::replay(&lab, |name| name.starts_with("routes_")).await;
    assert_eq!(checked, 27);
}

#[tokio::test]
async fn reconfigure_sends_interface_routes_configure() {
    let lab = lab_with(&[]);
    crate::lab::replay(&lab, |name| name.starts_with("routes_")).await;
    let configured = lab
        .configd
        .sent()
        .iter()
        .filter(|sent| sent.as_str() == "interface routes configure")
        .count();
    assert_eq!(configured, 2, "the two POSTs, not the GET");
}

/// A route moved keeps its first network for the apply to remove (once, until applied), and
/// a deleted one leaves its network: `/tmp/delete_route_<uuid>.todo`, which
/// rc.routing_configure reads and removes.
#[tokio::test]
async fn a_moved_or_deleted_route_is_left_for_the_apply_to_remove() {
    let lab = lab_with(&[]);
    let left = |lab: &crate::lab::Lab| {
        let mut found: Vec<String> = std::fs::read_dir(lab.dir.path().join("tmp"))
            .unwrap()
            .flatten()
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.starts_with("delete_route_") && name.ends_with(".todo")
            })
            .map(|entry| std::fs::read_to_string(entry.path()).unwrap())
            .collect();
        found.sort();
        found
    };
    let until = |last: &'static str| {
        move |name: &str| {
            let cases = [
                "routes_add_gateway",
                "routes_gateway_list",
                "routes_status",
                "routes_add",
                "routes_add_second",
                "routes_set_network",
                "routes_set_again",
                "routes_del_second",
            ];
            let end = cases.iter().position(|case| *case == last).unwrap();
            cases[..=end].contains(&name)
        }
    };
    crate::lab::replay(&lab, until("routes_set_again")).await;
    assert_eq!(left(&lab), ["10.9.0.0/16"]);
    let lab = lab_with(&[]);
    crate::lab::replay(&lab, until("routes_del_second")).await;
    assert_eq!(left(&lab), ["10.8.0.0/24", "10.9.0.0/16"]);
}
