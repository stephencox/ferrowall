//! `www/getserviceproviders.php`: the mobile providers the Point-to-Point edit page offers,
//! from the contrib `mobile-broadband-provider-info/serviceproviders.xml` and the country
//! names in `iana/tzdata-iso3166.tab`, read directly. It answers at its own path, as the
//! page's script asks it, in the page's own text: `name:code` lines for the countries, a
//! country's provider names, a provider's `name:apn` plans (`name:CDMA` for a CDMA one), or a
//! plan's `<connection>` XML. `$_REQUEST`: a posted value over the query's.

use std::path::Path;

use ferrowall_model::{Document, Element};
use serde_json::Value;

use crate::mvc::response::HTML;

/// The answer's content type and body.
pub fn answer(contrib: &Path, request: &Value) -> (&'static str, String) {
    let field = |name: &str| request.get(name).map(crate::php::string);
    let providers = std::fs::read_to_string(
        contrib.join("mobile-broadband-provider-info/serviceproviders.xml"),
    )
    .ok()
    .and_then(|xml| Document::parse(&xml).ok());
    let countries: Vec<&Element> = providers
        .as_ref()
        .map(|doc| doc.root.children_named("country").collect())
        .unwrap_or_default();
    match (field("country"), field("provider"), field("plan")) {
        (Some(country), None, _) => (HTML, providers_list(&countries, &country)),
        (Some(country), Some(provider), Some(plan)) => (
            "application/xml;",
            provider_plan_data(&countries, &country, &provider, &plan),
        ),
        (Some(country), Some(provider), None) => {
            (HTML, provider_plans_list(&countries, &country, &provider))
        }
        (None, ..) => (HTML, country_list(contrib, &countries)),
    }
}

/// `(string)$element->$name`: the first such child's text, empty without one.
fn child(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

/// `get_country_codes()`: the codes and names of `tzdata-iso3166.tab`, in its order.
fn country_codes(contrib: &Path) -> Vec<(String, String)> {
    let table =
        std::fs::read_to_string(contrib.join("iana/tzdata-iso3166.tab")).unwrap_or_default();
    table
        .lines()
        .filter_map(|line| {
            let (code, name) = line.split_once('\t')?;
            let valid = code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_uppercase());
            valid.then(|| (code.to_string(), name.trim().to_string()))
        })
        .collect()
}

/// `country_list()`: for each country in the providers file, its name and code.
fn country_list(contrib: &Path, countries: &[&Element]) -> String {
    let codes = country_codes(contrib);
    let mut out = String::new();
    for country in countries {
        for (code, name) in &codes {
            if country.attr("code") == Some(code.to_lowercase().as_str()) {
                out.push_str(&format!("{name}:{code}\n"));
            }
        }
    }
    out
}

/// `get_country_providers($country)`: the country's providers, none for an unknown one.
fn country_providers<'a>(countries: &[&'a Element], country: &str) -> Vec<&'a Element> {
    countries
        .iter()
        .find(|found| found.attr("code") == Some(country.to_lowercase().as_str()))
        .map(|found| found.elements().collect())
        .unwrap_or_default()
}

fn named<'a>(countries: &[&'a Element], country: &str, provider: &str) -> Vec<&'a Element> {
    country_providers(countries, country)
        .into_iter()
        .filter(|sp| child(sp, "name").to_lowercase() == provider.to_lowercase())
        .collect()
}

fn providers_list(countries: &[&Element], country: &str) -> String {
    country_providers(countries, country)
        .iter()
        .map(|sp| format!("{}\n", child(sp, "name")))
        .collect()
}

/// `!empty($element)` of a SimpleXML child: there, with children, attributes or text.
fn present(element: Option<&Element>) -> bool {
    element.is_some_and(|found| {
        found.elements().next().is_some()
            || !found.attributes.is_empty()
            || !found.text().is_empty()
    })
}

fn provider_plans_list(countries: &[&Element], country: &str, provider: &str) -> String {
    let mut out = String::new();
    for sp in named(countries, country, provider) {
        if present(sp.child("gsm")) {
            for apn in sp
                .child("gsm")
                .into_iter()
                .flat_map(|gsm| gsm.children_named("apn"))
            {
                let name = child(apn, "name");
                let name = if name.is_empty() { apn.text() } else { name };
                let line = format!("{name}:{}", apn.attr("value").unwrap_or_default());
                out.push_str(line.trim());
                out.push('\n');
            }
        }
        if present(sp.child("cdma")) {
            for cdma in sp.children_named("cdma") {
                let name = if present(cdma.child("name")) {
                    child(cdma, "name")
                } else {
                    child(sp, "name")
                };
                out.push_str(&format!("{}:CDMA\n", name.trim()));
            }
        }
    }
    out
}

fn provider_plan_data(
    countries: &[&Element],
    country: &str,
    provider: &str,
    connection: &str,
) -> String {
    let mut out = String::from("<?xml version=\"1.0\" ?>\n<connection>\n");
    if let Some(sp) = named(countries, country, provider).first() {
        let conndata = if connection.to_uppercase() == "CDMA" {
            sp.child("cdma")
        } else {
            sp.child("gsm")
                .into_iter()
                .flat_map(|gsm| gsm.children_named("apn"))
                .filter(|apn| apn.attr("value") == Some(connection))
                .last()
        };
        if let Some(data) = conndata.filter(|data| present(Some(data))) {
            out.push_str(&format!("<apn>{connection}</apn>\n"));
            out.push_str(&format!(
                "<username>{}</username>\n",
                child(data, "username")
            ));
            out.push_str(&format!(
                "<password>{}</password>\n",
                child(data, "password")
            ));
            for dns in data.children_named("dns") {
                out.push_str(&format!("<dns>{}</dns>\n", dns.text()));
            }
        }
    }
    out.push_str("</connection>");
    out
}
