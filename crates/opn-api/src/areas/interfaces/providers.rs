//! `getserviceproviders.php`: the mobile service-provider picker of
//! `interfaces_ppps_edit.php` (Link Type PPP), read from the same
//! `contrib/mobile-broadband-provider-info/serviceproviders.xml` and
//! `contrib/iana/tzdata-iso3166.tab` PHP uses.
//!
//! `GET /api/interfaces/ppp_settings/service_providers[?country=..[&provider=..[&plan=..]]]`
//! answers the four PHP branches as JSON: `countries` (name, code), `providers`,
//! `plans` (name, value) and `connection` (apn, username, password, dns).

use opn_model::{Document, Element};
use serde_json::{json, Value};

pub const CONTRIB: &str = "/usr/local/opnsense/contrib";

pub struct Providers {
    document: Document,
    countries: Vec<(String, String)>,
}

/// `get_country_codes()`: `XX\tName` lines of the ISO 3166 table.
pub fn country_codes(table: &str) -> Vec<(String, String)> {
    table
        .lines()
        .filter_map(|line| {
            let (code, name) = line.split_once('\t')?;
            (code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_uppercase())).then(|| (code.to_string(), name.trim().to_string()))
        })
        .collect()
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

impl Providers {
    pub fn load(dir: &str) -> Option<Providers> {
        let xml = std::fs::read_to_string(format!("{dir}/mobile-broadband-provider-info/serviceproviders.xml")).ok()?;
        let table = std::fs::read_to_string(format!("{dir}/iana/tzdata-iso3166.tab")).unwrap_or_default();
        Providers::parse(&xml, &table)
    }

    pub fn parse(xml: &str, table: &str) -> Option<Providers> {
        Some(Providers { document: Document::parse(xml).ok()?, countries: country_codes(table) })
    }

    fn country(&self, code: &str) -> Option<&Element> {
        let code = code.to_lowercase();
        self.document.root.children_named("country").find(|country| country.attr("code") == Some(code.as_str()))
    }

    fn provider(&self, country: &str, provider: &str) -> Option<&Element> {
        let wanted = provider.to_lowercase();
        self.country(country)?.children_named("provider").find(|item| text(item, "name").to_lowercase() == wanted)
    }

    /// `country_list()`: per country of the XML (in its order), each table name that matches.
    pub fn countries(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for country in self.document.root.children_named("country") {
            for (code, name) in &self.countries {
                if country.attr("code") == Some(code.to_lowercase().as_str()) {
                    out.push((name.clone(), code.clone()));
                }
            }
        }
        out
    }

    /// `providers_list($country)`.
    pub fn providers(&self, country: &str) -> Vec<String> {
        self.country(country).map(|country| country.children_named("provider").map(|provider| text(provider, "name")).collect()).unwrap_or_default()
    }

    /// `provider_plans_list($country, $provider)`: (name, value), CDMA plans as value `CDMA`.
    pub fn plans(&self, country: &str, provider: &str) -> Vec<(String, String)> {
        let Some(item) = self.provider(country, provider) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(gsm) = item.child("gsm") {
            for apn in gsm.children_named("apn") {
                let name = text(apn, "name");
                let name = if name.is_empty() { apn.text() } else { name };
                let line = format!("{name}:{}", apn.attr("value").unwrap_or(""));
                let (name, value) = line.trim().split_once(':').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or_default();
                out.push((name, value));
            }
        }
        for cdma in item.children_named("cdma") {
            let name = text(cdma, "name");
            out.push((if name.is_empty() { text(item, "name") } else { name }.trim().to_string(), "CDMA".to_string()));
        }
        out
    }

    /// `provider_plan_data($country, $provider, $plan)`: the `<connection>` it prints.
    pub fn connection(&self, country: &str, provider: &str, plan: &str) -> Value {
        let Some(item) = self.provider(country, provider) else {
            return json!({});
        };
        let data = if plan.eq_ignore_ascii_case("CDMA") {
            item.child("cdma")
        } else {
            item.child("gsm").and_then(|gsm| gsm.children_named("apn").filter(|apn| apn.attr("value") == Some(plan)).last())
        };
        match data {
            Some(data) => json!({
                "apn": plan,
                "username": text(data, "username"),
                "password": text(data, "password"),
                "dns": data.children_named("dns").map(Element::text).collect::<Vec<_>>(),
            }),
            None => json!({}),
        }
    }

    /// The four branches of the script, keyed by the posted fields.
    pub fn answer(&self, country: Option<&str>, provider: Option<&str>, plan: Option<&str>) -> Value {
        match (country, provider, plan) {
            (None, _, _) => json!({"countries": self.countries().into_iter().map(|(name, code)| json!({"name": name, "code": code})).collect::<Vec<_>>()}),
            (Some(country), None, _) => json!({"providers": self.providers(country)}),
            (Some(country), Some(provider), None) => {
                json!({"plans": self.plans(country, provider).into_iter().map(|(name, value)| json!({"name": name, "value": value})).collect::<Vec<_>>()})
            }
            (Some(country), Some(provider), Some(plan)) => json!({"connection": self.connection(country, provider, plan)}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/interfaces/serviceproviders");

    fn golden(name: &str) -> String {
        std::fs::read_to_string(format!("{DIR}/{name}")).unwrap()
    }

    /// The text getserviceproviders.php printed on the guest (26.7) for the
    /// same queries, against a two-country extract of its XML.
    #[test]
    fn answers_match_the_php_script_output() {
        let providers = Providers::load(DIR).unwrap();
        let countries: Vec<String> = providers.countries().into_iter().map(|(name, code)| format!("{name}:{code}")).collect();
        assert_eq!(countries, ["Angola:AO", "New Zealand:NZ"]);
        let lines = |text: String| text.lines().filter(|line| !line.is_empty()).map(str::to_string).collect::<Vec<_>>();
        assert_eq!(providers.providers("NZ"), lines(golden("sp-nz.txt")));
        assert_eq!(providers.providers("ao"), lines(golden("sp-ao.txt")));
        let plans = |country, provider| providers.plans(country, provider).into_iter().map(|(name, value)| format!("{name}:{value}")).collect::<Vec<_>>();
        assert_eq!(plans("NZ", "Telecom New Zealand"), lines(golden("sp-nz-telecom.txt")));
        assert_eq!(plans("AO", "Movinet"), lines(golden("sp-ao-movinet.txt")));
        assert_eq!(
            providers.connection("NZ", "telecom new zealand", "internet.telecom.co.nz"),
            json!({"apn": "internet.telecom.co.nz", "username": "", "password": "", "dns": ["202.27.156.72", "202.27.158.40"]})
        );
        assert!(golden("sp-nz-telecom-plan.xml").contains("<dns>202.27.158.40</dns>"));
        assert_eq!(providers.connection("AO", "Movinet", "CDMA"), json!({"apn": "CDMA", "username": "uname", "password": "", "dns": []}));
        assert!(golden("sp-ao-movinet-cdma.xml").contains("<username>uname</username>"));
        assert_eq!(providers.answer(Some("ZZ"), None, None), json!({"providers": []}));
        assert_eq!(providers.answer(Some("NZ"), Some("nobody"), Some("x")), json!({"connection": {}}));
    }
}
