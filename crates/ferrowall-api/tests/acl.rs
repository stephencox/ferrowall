//! The ACL, against acl.php's recording of OPNsense 26.7.10's Core\ACL for test users added to
//! the lab config, over URIs built from every installed ACL pattern.

use std::net::IpAddr;
use std::path::PathBuf;

use ferrowall_api::acl::{url_match, Acl};
use ferrowall_model::{Document, Element};
use serde_json::Value;

fn testdata(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join(path)
}

fn golden(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(testdata("goldens").join(name)).unwrap()).unwrap()
}

/// The lab config with acl.php's users and groups, added the way it adds them.
fn config() -> Document {
    let cases = golden("acl.cases.json");
    let lab = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ferrowall-model/testdata/xml/lab.in.xml");
    let mut doc = Document::parse(&std::fs::read_to_string(lab).unwrap()).unwrap();
    let system = doc.root.child_mut("system").unwrap();
    let users = cases["users"].as_array().unwrap();
    let uid = |index: usize| (4000 + index).to_string();
    for (index, user) in users.iter().enumerate() {
        let node = system.append_element("user");
        node.append_element("name")
            .set_text(user["name"].as_str().unwrap());
        node.append_element("uid").set_text(&uid(index));
        node.append_element("scope").set_text("user");
        node.append_element("priv")
            .set_text(user["priv"].as_str().unwrap());
        if let Some(page) = user["landing_page"].as_str() {
            node.append_element("landing_page").set_text(page);
        }
    }
    let members = |group: &str| -> Vec<String> {
        users
            .iter()
            .enumerate()
            .filter(|(_, user)| user["group"].as_str() == Some(group))
            .map(|(index, _)| uid(index))
            .collect()
    };
    for (index, group) in cases["groups"].as_array().unwrap().iter().enumerate() {
        let node = system.append_element("group");
        let name = group["name"].as_str().unwrap();
        node.append_element("name").set_text(name);
        node.append_element("gid")
            .set_text(&(5000 + index).to_string());
        node.append_element("priv")
            .set_text(group["priv"].as_str().unwrap());
        node.append_element("source_networks")
            .set_text(group["source_networks"].as_str().unwrap());
        node.append_element("member")
            .set_text(&members(name).join(","));
    }
    let admins: &mut Element = system
        .elements_mut()
        .find(|group| {
            group.name == "group"
                && group.child("name").map(Element::text).as_deref() == Some("admins")
        })
        .unwrap();
    let member = admins.child_mut("member").unwrap();
    let joined = format!("{},{}", member.text(), members("admins").join(","));
    member.set_text(&joined);
    doc
}

fn acl() -> Acl {
    Acl::load(&testdata("app"))
}

#[test]
fn url_match_matches_php() {
    let cases = golden("acl.cases.json");
    let recorded = golden("acl.php.json");
    for (case, expected) in cases["url_match"]
        .as_array()
        .unwrap()
        .iter()
        .zip(recorded["url_match"].as_array().unwrap())
    {
        let (mask, url) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
        assert_eq!(
            url_match(mask, url),
            expected.as_bool().unwrap(),
            "{mask} {url}"
        );
    }
}

fn assert_access_matches_php(user: &str) {
    let cases = golden("acl.cases.json");
    let recorded = golden("acl.php.json");
    let doc = config();
    let acl = acl();
    let should_change =
        cases["users"].as_array().unwrap().iter().any(|case| {
            case["name"] == user && case["should_change_password"] == Value::Bool(true)
        });
    for (remote, bits) in recorded["access"][user].as_object().unwrap() {
        let remote: IpAddr = remote.parse().unwrap();
        for (uri, bit) in cases["uris"]
            .as_array()
            .unwrap()
            .iter()
            .zip(bits.as_str().unwrap().chars())
        {
            let uri = uri.as_str().unwrap();
            assert_eq!(
                acl.is_page_accessible(&doc, user, remote, uri, should_change),
                bit == '1',
                "{user} from {remote}: {uri}"
            );
        }
    }
}

macro_rules! page_access_matches_php {
    ($($test:ident => $user:literal,)*) => {
        $(
            #[test]
            fn $test() {
                assert_access_matches_php($user);
            }
        )*
    };
}

page_access_matches_php! {
    page_access_matches_php_for_page_all => "a_all",
    page_access_matches_php_for_two_privileges => "a_two",
    page_access_matches_php_for_source_networks => "a_net",
    page_access_matches_php_for_readonly => "a_readonly",
    page_access_matches_php_for_a_password_change => "a_change",
    page_access_matches_php_for_a_landing_page => "a_landing",
    page_access_matches_php_for_api_only => "a_api_only",
    page_access_matches_php_for_the_admins_group => "a_admin_group",
    page_access_matches_php_for_a_network_limited_privilege => "a_net_readonly",
}

#[test]
fn privileges_and_landing_pages_match_php() {
    let cases = golden("acl.cases.json");
    let recorded = golden("acl.php.json");
    let doc = config();
    let acl = acl();
    for user in cases["users"].as_array().unwrap() {
        let name = user["name"].as_str().unwrap();
        let should_change = user["should_change_password"] == Value::Bool(true);
        for (remote, privileges) in recorded["privileges"][name].as_object().unwrap() {
            let address: Option<IpAddr> = remote.parse().ok();
            for (privilege, expected) in privileges.as_object().unwrap() {
                assert_eq!(
                    acl.has_privilege(&doc, name, privilege, address),
                    expected.as_bool().unwrap(),
                    "{name} {privilege} from {remote}"
                );
            }
        }
        for (remote, expected) in recorded["landing"][name].as_object().unwrap() {
            let remote: IpAddr = remote.parse().unwrap();
            assert_eq!(
                acl.landing_page(&doc, name, remote, should_change)
                    .as_deref(),
                expected.as_str(),
                "{name} from {remote}"
            );
        }
    }
}

#[test]
fn a_later_module_replaces_an_acl_id() {
    let dir = tempfile::tempdir().unwrap();
    let write = |module: &str, pattern: &str| {
        let at = dir.path().join(format!("models/OPNsense/{module}/ACL"));
        std::fs::create_dir_all(&at).unwrap();
        std::fs::write(
            at.join("ACL.xml"),
            format!("<acl><page-x><name>X</name><patterns><pattern>{pattern}</pattern></patterns></page-x></acl>"),
        )
        .unwrap();
    };
    write("Alpha", "ui/alpha/*");
    write("Beta", "ui/beta/*");
    let acl = Acl::load(dir.path());
    let doc = Document::parse(
        "<opnsense><system><user><name>u</name><uid>1</uid><priv>page-x</priv></user></system></opnsense>",
    )
    .unwrap();
    let here: IpAddr = "127.0.0.1".parse().unwrap();
    assert!(acl.is_page_accessible(&doc, "u", here, "/ui/beta/x", false));
    assert!(!acl.is_page_accessible(&doc, "u", here, "/ui/alpha/x", false));
}

#[test]
fn a_landing_page_skips_only_api_slash_patterns() {
    // 26.7.11's getLandingPage() skips patterns starting with `api/`, not every `api…`.
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("models/OPNsense/Alpha/ACL");
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(
        at.join("ACL.xml"),
        "<acl><page-x><name>X</name><patterns><pattern>api/alpha/*</pattern>\
         <pattern>apidocs.php*</pattern><pattern>ui/alpha/*</pattern></patterns></page-x></acl>",
    )
    .unwrap();
    let acl = Acl::load(dir.path());
    let doc = Document::parse(
        "<opnsense><system><user><name>u</name><uid>1</uid><priv>page-x</priv></user></system></opnsense>",
    )
    .unwrap();
    let here: IpAddr = "127.0.0.1".parse().unwrap();
    assert_eq!(
        acl.landing_page(&doc, "u", here, false).as_deref(),
        Some("apidocs.php")
    );
}
