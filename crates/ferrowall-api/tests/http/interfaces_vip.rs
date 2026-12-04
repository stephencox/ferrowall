//! Virtual IPs: Settings (`Interfaces/Api/VipSettingsController.php`), against the stock
//! API's sequence recorded on the throwaway VM (`interfaces_vip_`), from the lab's alias and
//! CARP VIP: VIPs added (one on the CARP VIP's VHID), refused, moved and renamed; the CARP VIP
//! kept for its alias; and, with an outbound NAT rule on the alias, the alias kept as it is.

use crate::interfaces::stored;
use crate::lab::{lab_with, replay_with_guests, send, sign_in, Lab, ROOT_PASSWORD};

const CARP: &str = "49c2be10-ac45-401e-a4e9-012a469fa947";
const ALIAS: &str = "e249f237-189a-4ab7-b407-296ce6ee180d";

fn vip_lab() -> Lab {
    let lab = lab_with(&[]);
    lab.configd.answer("interface vip configure", "OK");
    lab
}

/// The guest step: an outbound NAT rule through the alias's address.
fn nat_rule(lab: &Lab) {
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    config.lock().unwrap();
    let outbound = config.document.find_or_create("nat/outbound");
    let rule = outbound.append_element("rule");
    rule.append_element("interface").set_text("lan");
    rule.append_element("target").set_text("10.0.2.240");
    rule.append_element("descr")
        .set_text("Out through the alias");
    config.save(&ferrowall_model::Revision::default()).unwrap();
}

async fn sequence(lab: &Lab, wanted: impl Fn(&str) -> bool) -> usize {
    replay_with_guests(lab, wanted, |name| {
        assert_eq!(name, "interfaces_vip_nat_setup");
        nat_rule(lab);
    })
    .await
}

fn vips(lab: &Lab) -> Vec<(String, String)> {
    stored(lab, "virtualip", "vip", "subnet")
}

#[tokio::test]
async fn the_vip_controller_answers_like_php_in_sequence() {
    let lab = vip_lab();
    assert_eq!(
        sequence(&lab, |name| name.starts_with("interfaces_vip_")).await,
        24
    );
}

/// The first VHID from 1 no VIP has (2, then 3, as the stock answered), and none when all
/// 255 are taken.
#[tokio::test]
async fn the_first_unused_vhid_is_offered() {
    let lab = vip_lab();
    let vhids = |name: &str| {
        name.starts_with("interfaces_vip_")
            && !name.contains("del")
            && !name.contains("nat")
            && !name.contains("set_used")
    };
    sequence(&lab, vhids).await;
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    config.lock().unwrap();
    let section = config.document.find_or_create("virtualip");
    for vhid in 1..=255 {
        let vip = section.append_element("vip");
        vip.set_attr("uuid", format!("00000000-0000-4000-8000-{vhid:012}"));
        for (tag, text) in [
            ("interface", "lan".to_string()),
            ("mode", "carp".to_string()),
            ("subnet", format!("10.1.{vhid}.1")),
            ("subnet_bits", "24".to_string()),
            ("vhid", vhid.to_string()),
        ] {
            vip.append_element(tag).set_text(&text);
        }
    }
    config.save(&ferrowall_model::Revision::default()).unwrap();
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        "/api/interfaces/vip_settings/get_unused_vhid",
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    assert_eq!(answer.body, r#"{"status":"not_found"}"#);
}

/// Review Focus 1: the CARP VIP an alias shares its VHID with stays, and so does the alias a
/// NAT rule uses, at its address.
#[tokio::test]
async fn a_carp_vip_with_aliases_is_not_deleted() {
    let lab = vip_lab();
    // The model get/set cases come after the deletes.
    let refused = |name: &str| {
        name.starts_with("interfaces_vip_")
            && !name.ends_with("_vip_del")
            && !name.contains("_model_")
    };
    sequence(&lab, refused).await;
    let left = vips(&lab);
    assert!(left.iter().any(|(uuid, _)| uuid == CARP));
    assert!(left.contains(&(ALIAS.into(), "10.0.2.240".into())));
}

/// A VIP moved or deleted leaves its old address in `/tmp/delete_vip_<uuid>.todo`, a line
/// each time, for the apply to remove.
#[tokio::test]
async fn a_deleted_vip_leaves_its_todo_for_reconfigure() {
    let lab = vip_lab();
    sequence(&lab, |name| name.starts_with("interfaces_vip_")).await;
    let mut todos: Vec<String> = std::fs::read_dir(lab.dir.path().join("tmp"))
        .unwrap()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("delete_vip_")
        })
        .map(|entry| std::fs::read_to_string(entry.path()).unwrap())
        .collect();
    todos.sort();
    assert_eq!(todos, ["10.0.2.242\n", "10.0.2.243\n10.0.2.244\n"]);
}

/// A message on the subnet or its bits shows on the `network` field the page edits.
#[tokio::test]
async fn a_subnet_message_is_shown_on_the_network_field() {
    let lab = vip_lab();
    assert_eq!(
        sequence(&lab, |name| name == "interfaces_vip_add_bits").await,
        1
    );
    let recorded = crate::lab::recording("interfaces_vip_add_bits");
    assert!(recorded["body"]
        .as_str()
        .unwrap()
        .contains(r#""vip.network":["#));
}

/// A VIP that isn't there is answered as `getBase()` answers it, `[]` (found by the area's
/// parity run, on a VM whose VIPs have other uuids).
#[tokio::test]
async fn a_vip_that_isnt_there_is_an_empty_answer() {
    let lab = vip_lab();
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "GET",
        "/api/interfaces/vip_settings/get_item/00000000-0000-4000-8000-000000000001",
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    assert_eq!((answer.status, answer.body.as_str()), (200, "[]"));
}

/// A stored subnet that isn't ASCII (a hand-edited config.xml) is deleted as PHP's
/// `Util::isLinkLocal()` regex takes it, not a link-local address, rather than crashing
/// the request (found by the final review).
#[tokio::test]
async fn a_vip_with_a_non_ascii_subnet_is_deleted() {
    let lab = vip_lab();
    let uuid = "00000000-0000-4000-8000-0000000000e9";
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    config.lock().unwrap();
    let vip = config
        .document
        .find_or_create("virtualip")
        .append_element("vip");
    vip.set_attr("uuid", uuid.to_string());
    for (tag, text) in [
        ("interface", "lan"),
        ("mode", "ipalias"),
        ("subnet", "fé80::1"),
        ("subnet_bits", "64"),
    ] {
        vip.append_element(tag).set_text(text);
    }
    config.save(&ferrowall_model::Revision::default()).unwrap();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        &format!("/api/interfaces/vip_settings/del_item/{uuid}"),
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        "{}",
    )
    .await;
    assert_eq!(
        (answer.status, answer.body.as_str()),
        (200, r#"{"result":"deleted"}"#)
    );
    let todo = lab.dir.path().join(format!("tmp/delete_vip_{uuid}.todo"));
    assert_eq!(std::fs::read_to_string(todo).unwrap(), "fé80::1\n");
}

/// 26.7.10: a moved VIP leaves its old address for the apply only once the save passed
/// validation; a refused move leaves nothing.
#[tokio::test]
async fn a_refused_move_leaves_no_todo() {
    let lab = vip_lab();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let headers = [
        ("cookie", format!("ferrowall_session={session}")),
        ("x-csrftoken", token),
        ("content-type", "application/json".to_string()),
    ];
    let set = |network: &'static str| {
        let headers = headers.clone();
        let lab = &lab;
        async move {
            send(
                &lab.router,
                "POST",
                &format!("/api/interfaces/vip_settings/set_item/{ALIAS}"),
                &headers,
                &serde_json::json!({"vip": {"network": network, "interface": "lan", "mode": "ipalias"}})
                    .to_string(),
            )
            .await
        }
    };
    let todo = lab.dir.path().join(format!("tmp/delete_vip_{ALIAS}.todo"));
    let refused = set("10.0.2.250/33").await;
    assert!(refused.body.contains("\"failed\""), "{}", refused.body);
    assert!(!todo.exists(), "a refused move leaves no todo");
    let saved = set("10.0.2.250/24").await;
    assert!(saved.body.contains("\"saved\""), "{}", saved.body);
    assert_eq!(std::fs::read_to_string(&todo).unwrap(), "10.0.2.240\n");
}
