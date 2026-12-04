//! Firewall: Categories and Groups (`Firewall/Api/CategoryController.php` and
//! `GroupController.php`), against the stock API's sequences recorded on the throwaway VM
//! (`firewall_category_`, `firewall_group_`) from the firewall lab: adds and refusals,
//! renames the rules follow, deletes of what rules or aliases use, the category CSV round
//! trip, and Apply.

use serde_json::{json, Value};

use crate::lab::{lab_with, replay, send, sign_in, with_firewall_lab, Lab, ROOT_PASSWORD};

const CATEGORY: &str = "17a36811-f22a-4bd4-aa9e-157af0447e76";
const GROUP: &str = "1bdbb104-a237-4eff-8fa0-9a55faac5d67";

fn firewall_lab() -> Lab {
    let lab = lab_with(&[]);
    with_firewall_lab(&lab);
    for action in ["interface invoke registration", "filter reload skip_alias"] {
        lab.configd.answer(action, "OK");
    }
    lab
}

fn document(lab: &Lab) -> ferrowall_model::Document {
    ferrowall_model::Config::open(&lab.dir.path().join("config.xml"))
        .unwrap()
        .document
}

fn text(doc: &ferrowall_model::Document, path: &str) -> Vec<String> {
    doc.find(path)
        .iter()
        .map(|element| element.text())
        .collect()
}

#[tokio::test]
async fn the_category_controller_answers_like_php_in_sequence() {
    let lab = firewall_lab();
    assert_eq!(
        replay(&lab, |name| name.starts_with("firewall_category_")).await,
        23
    );
}

#[tokio::test]
async fn the_group_controller_answers_like_php_in_sequence() {
    let lab = firewall_lab();
    assert_eq!(
        replay(&lab, |name| name.starts_with("firewall_group_")).await,
        17
    );
    // The rename's registration ran, as PHP runs it after the save.
    assert!(lab
        .configd
        .sent()
        .iter()
        .any(|event| event == "interface invoke registration"));
}

#[tokio::test]
async fn a_category_or_group_in_use_is_not_deleted() {
    let lab = firewall_lab();
    let before = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    let refused =
        |name: &str| ["firewall_category_del_in_use", "firewall_group_del_in_use"].contains(&name);
    assert_eq!(replay(&lab, refused).await, 2);
    let after = std::fs::read_to_string(lab.dir.path().join("config.xml")).unwrap();
    assert_eq!(after, before);
    let doc = document(&lab);
    assert!(doc
        .find("OPNsense/Firewall/Category/categories/category")
        .iter()
        .any(|category| category.attr("uuid") == Some(CATEGORY)));
    assert!(doc
        .find("ifgroups/ifgroupentry")
        .iter()
        .any(|group| group.attr("uuid") == Some(GROUP)));
}

#[tokio::test]
async fn renaming_a_category_or_group_rewrites_its_rules() {
    let lab = firewall_lab();
    let renames =
        |name: &str| ["firewall_category_set_rename", "firewall_group_set_rename"].contains(&name);
    assert_eq!(replay(&lab, renames).await, 2);
    // The group's rename registers the interfaces again, as PHP does after the save.
    assert!(lab
        .configd
        .sent()
        .iter()
        .any(|event| event == "interface invoke registration"));
    let doc = document(&lab);
    assert_eq!(
        text(&doc, "filter/rule/category"),
        ["lab_cat_other,lab_cat2"]
    );
    assert_eq!(text(&doc, "filter/rule/interface"), ["lab_grp_two"]);
    assert_eq!(
        text(&doc, "nat/outbound/rule/source/network")[0],
        "lab_grp_two"
    );
    assert_eq!(text(&doc, "nat/outbound/rule/target"), ["lab_grp_two"]);
    assert!(text(&doc, "OPNsense/Firewall/Filter/rules/rule/interface")
        .contains(&"lab_grp_two".to_string()));
}

#[tokio::test]
async fn a_category_upload_answers_like_php() {
    let lab = firewall_lab();
    replay(&lab, |name| name.starts_with("firewall_category_")).await;
    // The good row beside a bad one and a duplicate pair: none of them saved, as the
    // second pass leaves nothing.
    let names = text(
        &document(&lab),
        "OPNsense/Firewall/Category/categories/category/name",
    );
    assert_eq!(names, ["lab_cat2", "rec_cat", "up_cat"]);
}

#[tokio::test]
async fn an_upload_matching_two_stored_items_adds_one_as_php_does() {
    // importRecordSet(): a key two stored items share is held as null, and `isset()` of a
    // null is false, so its "Duplicate key entry found" branch never runs: the record is
    // added, then refused by the name's UniqueConstraint, and nothing is saved.
    let lab = firewall_lab();
    let path = lab.dir.path().join("config.xml");
    let mut config = ferrowall_model::Config::open(&path).unwrap();
    let categories = config
        .document
        .find_or_create("OPNsense/Firewall/Category/categories");
    let twin = categories.append_element("category");
    twin.set_attr("uuid", "27a36811-f22a-4bd4-aa9e-157af0447e76");
    twin.append_element("name").set_text("lab_cat");
    twin.append_element("auto").set_text("0");
    twin.append_element("color").set_text("");
    std::fs::write(&path, config.document.to_xml()).unwrap();
    let before = std::fs::read_to_string(&path).unwrap();
    let (session, token) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = send(
        &lab.router,
        "POST",
        "/api/firewall/category/upload",
        &[
            ("cookie", format!("ferrowall_session={session}")),
            ("x-csrftoken", token),
            ("content-type", "application/json".into()),
        ],
        &json!({ "payload": "name;color\nlab_cat;000000\n" }).to_string(),
    )
    .await;
    let answer: Value = serde_json::from_str(&answer.body).unwrap();
    let messages: Vec<&Value> = answer["validations"].as_array().unwrap().iter().collect();
    assert!(
        messages
            .iter()
            .all(|found| found["message"] != "Duplicate key entry found"),
        "{answer}"
    );
    assert!(
        messages
            .iter()
            .any(|found| found["field"] == "name" && found["sequence"] == 0),
        "{answer}"
    );
    assert_eq!(answer["inserted"], 1);
    assert_eq!(answer["updated"], 0);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
}
