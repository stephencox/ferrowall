//! `Auth/LDAP.php`: find the user by the server's naming attribute (as the bind DN, or
//! anonymously), bind as them with their password, read their properties when asked, and
//! keep their local groups in step with `memberOf` when the server says so.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use ldap3::{DerefAliases, LdapConn, LdapConnSettings, Scope, SearchEntry, SearchOptions};
use serde_json::{json, Map, Value};

use ferrowall_model::syslog::Facility;

use super::text;

/// `LDAP_OPT_X_TLS_CACERTFILE`: the system's trusted authorities.
pub const CA_FILE: &str = "/usr/local/etc/ssl/cert.pem";

/// `connect()`'s default `$timeout`, seconds.
const TIMEOUT: u64 = 30;

/// A configured LDAP server (`LDAP::setProperties()`).
#[derive(Debug, Clone)]
pub struct Ldap {
    url: String,
    start_tls: bool,
    tls: bool,
    base: String,
    bind_dn: String,
    bind_password: String,
    user_attribute: String,
    extended_query: String,
    containers: String,
    one_level: bool,
    read_properties: bool,
    pub sync_memberof: bool,
    pub sync_memberof_constraint: bool,
    pub sync_create_local_users: bool,
    memberof_attribute: String,
    pub sync_memberof_groups: String,
    pub sync_default_groups: String,
    pub case_insensitive: bool,
    /// Where its errors are logged: its caller's `openlog()`.
    log_as: (Facility, &'static str),
}

/// What an attempt came to: bound as the user or not, the user's properties
/// (`getLastAuthProperties()`), the errors (`getLastAuthErrors()`), and their `memberOf`.
#[derive(Debug, Default)]
pub struct Answer {
    pub bound: bool,
    pub properties: Map<String, Value>,
    pub errors: Map<String, Value>,
    pub memberof: String,
}

/// `ldap_escape($text, '', LDAP_ESCAPE_FILTER)`.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str(r"\5c"),
            '*' => out.push_str(r"\2a"),
            '(' => out.push_str(r"\28"),
            ')' => out.push_str(r"\29"),
            '\0' => out.push_str(r"\00"),
            other => out.push(other),
        }
    }
    out
}

/// `searchUsers()`'s filter: the naming attribute (lower-cased) equal to the escaped name,
/// and with the extended query when there is one.
pub fn user_filter(attribute: &str, user: &str, extended: &str) -> String {
    let attribute = attribute.to_lowercase();
    let user = escape(user);
    if extended.is_empty() {
        format!("({attribute}={user})")
    } else {
        format!("(&({attribute}={user})({extended}))")
    }
}

/// `ldap_err2string()` for the codes a bind or search meets.
fn error_string(code: i64) -> &'static str {
    match code {
        0 => "Success",
        1 => "Operations error",
        2 => "Protocol error",
        3 => "Time limit exceeded",
        32 => "No such object",
        34 => "Invalid DN syntax",
        48 => "Inappropriate authentication",
        49 => "Invalid credentials",
        50 => "Insufficient access",
        51 => "Server is busy",
        52 => "Server is unavailable",
        53 => "Server is unwilling to perform",
        -5 => "Timed out",
        _ => "Can't contact LDAP server",
    }
}

/// The authorities in `path` for the TLS verification `LDAP_OPT_X_TLS_HARD` asks for.
fn tls_config(path: &Path) -> Option<Arc<rustls::ClientConfig>> {
    use rustls_pki_types::pem::PemObject;
    let mut roots = rustls::RootCertStore::empty();
    for certificate in rustls_pki_types::CertificateDer::pem_file_iter(path)
        .ok()?
        .flatten()
    {
        let _ = roots.add(certificate);
    }
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .ok()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Some(Arc::new(config))
}

impl Ldap {
    pub fn from_server(server: &ferrowall_model::Element) -> Ldap {
        let value = |name: &str| text(server, name);
        let set = |name: &str| !super::php_empty(&value(name));
        let urltype = value("ldap_urltype");
        let (scheme, start_tls, tls) = if urltype.contains("Standard") {
            ("ldap://", false, false)
        } else if urltype.contains("StartTLS") {
            ("ldap://", true, true)
        } else {
            ("ldaps://", false, true)
        };
        let host = value("host");
        let host = if host.contains("::") {
            format!("[{host}]")
        } else {
            host
        };
        let port = value("ldap_port");
        let url = if super::php_empty(&port) {
            format!("{scheme}{host}")
        } else {
            format!("{scheme}{host}:{port}")
        };
        let memberof = value("ldap_attr_memberof");
        Ldap {
            url,
            start_tls,
            tls,
            base: value("ldap_basedn"),
            bind_dn: value("ldap_binddn"),
            bind_password: value("ldap_bindpw"),
            user_attribute: value("ldap_attr_user"),
            extended_query: value("ldap_extended_query"),
            containers: value("ldap_authcn"),
            one_level: value("ldap_scope") == "one",
            read_properties: set("ldap_read_properties"),
            sync_memberof: set("ldap_sync_memberof"),
            sync_memberof_constraint: set("ldap_sync_memberof_constraint"),
            sync_create_local_users: set("ldap_sync_create_local_users"),
            memberof_attribute: if super::php_empty(&memberof) {
                "memberOf".into()
            } else {
                memberof
            },
            sync_memberof_groups: value("ldap_sync_memberof_groups"),
            sync_default_groups: value("ldap_sync_default_groups"),
            case_insensitive: set("caseInSensitiveUsernames"),
            log_as: (Facility::Auth, "audit"),
        }
    }

    /// The picker's connector (`system_usermanager_settings_ldapacpicker.php`): a server from
    /// the edit form's fields, searching the base DN (no containers) over the whole subtree.
    /// Its URL rule is the server's: Standard and StartTLS on ldap://, anything else ldaps://.
    pub fn picker(
        host: &str,
        port: &str,
        urltype: &str,
        base: &str,
        bind_dn: &str,
        bind_password: &str,
    ) -> Ldap {
        let fields = format!(
            "<authserver><ldap_urltype>{}</ldap_urltype><ldap_port>{}</ldap_port><ldap_basedn>{}</ldap_basedn>\
             <ldap_binddn>{}</ldap_binddn><ldap_bindpw>{}</ldap_bindpw><host>{}</host></authserver>",
            xml(urltype), xml(port), xml(base), xml(bind_dn), xml(bind_password), xml(host)
        );
        let doc = ferrowall_model::Document::parse(&fields).expect("escaped fields parse");
        Ldap {
            log_as: (Facility::User, "opnsense"),
            ..Ldap::from_server(&doc.root)
        }
    }

    /// The facility and ident its errors are logged with.
    pub fn log_target(&self) -> (Facility, &'static str) {
        self.log_as
    }

    /// `connect($url, $dn, $password)`: a connection bound as `dn` (anonymously when empty),
    /// or the errors as `logLdapError()` keeps them.
    fn connect(
        &self,
        dn: &str,
        password: &str,
        errors: &mut Map<String, Value>,
    ) -> Option<LdapConn> {
        let mut settings = LdapConnSettings::new()
            .set_conn_timeout(Duration::from_secs(TIMEOUT))
            .set_starttls(self.start_tls);
        if self.tls {
            match tls_config(Path::new(CA_FILE)) {
                Some(config) => settings = settings.set_config(config),
                None => {
                    errors.insert("ldap_error".into(), json!(error_string(-1)));
                    return None;
                }
            }
        }
        let mut conn = match LdapConn::with_settings(settings, &self.url) {
            Ok(conn) => conn,
            Err(err) => {
                let message = if self.start_tls {
                    "Could not startTLS on ldap connection"
                } else {
                    "LDAP bind error"
                };
                log(self.log_as, message, &err.to_string(), error_string(-1));
                errors.insert("ldap_error".into(), json!(error_string(-1)));
                return None;
            }
        };
        conn.with_timeout(Duration::from_secs(TIMEOUT));
        conn.with_search_options(SearchOptions::new().deref(DerefAliases::Searching));
        match conn.simple_bind(dn, password) {
            Ok(result) if result.rc == 0 => Some(conn),
            Ok(result) => {
                let code = i64::from(result.rc);
                log(
                    self.log_as,
                    "LDAP bind error",
                    &result.text,
                    error_string(code),
                );
                if !result.text.is_empty() {
                    errors.insert(
                        "error".into(),
                        json!(result.text.replace(['\n', '\r', '\t'], " ")),
                    );
                }
                errors.insert("ldap_error".into(), json!(error_string(code)));
                None
            }
            Err(err) => {
                log(
                    self.log_as,
                    "LDAP bind error",
                    &err.to_string(),
                    error_string(-1),
                );
                errors.insert("ldap_error".into(), json!(error_string(-1)));
                None
            }
        }
    }

    /// `search($filter)`: each search path (the containers, else the base DN), its entries
    /// in turn, attribute names lower-cased as `ldap_get_entries()` gives them.
    fn search(&self, conn: &mut LdapConn, filter: &str, attributes: &[String]) -> Vec<SearchEntry> {
        let paths: Vec<&str> = if self.containers.is_empty() {
            vec![self.base.as_str()]
        } else {
            self.containers.split(';').collect()
        };
        let scope = if self.one_level {
            Scope::OneLevel
        } else {
            Scope::Subtree
        };
        let mut found = Vec::new();
        for path in paths {
            let Ok(result) = conn.search(path, scope, filter, attributes) else {
                continue;
            };
            let Ok((entries, _)) = result.success() else {
                continue;
            };
            for entry in entries {
                let mut entry = SearchEntry::construct(entry);
                entry.attrs = entry
                    .attrs
                    .into_iter()
                    .map(|(name, values)| (name.to_lowercase(), values))
                    .collect();
                found.push(entry);
            }
        }
        found
    }

    /// `listOUs()`: the containers (`ou=*` or `cn=Users`) the bind DN can see.
    pub fn list_containers(&self) -> Result<Vec<String>, String> {
        let mut errors = Map::new();
        let Some(mut conn) = self.connect(&self.bind_dn, &self.bind_password, &mut errors) else {
            return Err(errors
                .get("ldap_error")
                .map(crate::php::string)
                .unwrap_or_default());
        };
        let attributes: Vec<String> = ["displayName", "cn", "name", "mail"]
            .map(String::from)
            .to_vec();
        let found: Vec<String> = self
            .search(&mut conn, "(|(ou=*)(cn=Users))", &attributes)
            .into_iter()
            .map(|entry| entry.dn)
            .collect();
        log(
            self.log_as,
            &format!("LDAP containers search result count: {}", found.len()),
            "",
            error_string(0),
        );
        Ok(found)
    }

    /// `_authenticate($username, $password)`.
    pub fn authenticate(&self, user: &str, password: &str) -> Answer {
        let mut answer = Answer::default();
        if password.is_empty() {
            // Never an anonymous bind as the user.
            return answer;
        }
        let Some(mut conn) = self.connect(&self.bind_dn, &self.bind_password, &mut answer.errors)
        else {
            return answer;
        };
        let attribute = self.user_attribute.to_lowercase();
        let attributes: Vec<String> = ["displayName", "cn", "name", "mail", attribute.as_str()]
            .into_iter()
            .map(String::from)
            .fold(Vec::new(), |mut list, name| {
                if !list.contains(&name) {
                    list.push(name);
                }
                list
            });
        let filter = user_filter(&attribute, user, &self.extended_query);
        let found = self
            .search(&mut conn, &filter, &attributes)
            .into_iter()
            .find(|entry| {
                [attribute.as_str(), "name"].iter().any(|name| {
                    entry
                        .attrs
                        .get(*name)
                        .is_some_and(|values| !values.is_empty())
                })
            });
        let Some(found) = found else {
            answer
                .errors
                .insert("error".into(), json!("User DN not found"));
            return answer;
        };
        let Some(mut conn) = self.connect(&found.dn, password, &mut answer.errors) else {
            return answer;
        };
        answer.bound = true;
        answer.properties.insert("dn".into(), json!(found.dn));
        if self.read_properties {
            let wanted = vec!["*".to_string(), self.memberof_attribute.clone()];
            let read = conn
                .search(&found.dn, Scope::Base, "(objectclass=*)", wanted)
                .ok()
                .and_then(|result| result.success().ok())
                .and_then(|(entries, _)| entries.into_iter().next())
                .and_then(ordered);
            if let Some(attributes) = read {
                for (name, values) in attributes {
                    // ldap_get_entries() lower-cases the names; a multi-valued one is joined.
                    let name = name.to_lowercase();
                    let joined = values.join("\n");
                    if name == self.memberof_attribute.to_lowercase() {
                        answer.memberof.clone_from(&joined);
                    }
                    answer.properties.insert(name, json!(joined));
                }
            }
        }
        answer
    }

    /// Whether a sign-in updates the user's groups: memberOf is followed only when it is
    /// read, and creating the local user syncs the default groups.
    pub fn syncs_groups(&self) -> bool {
        (self.sync_memberof && self.read_properties) || self.sync_create_local_users
    }

    /// The `memberOf` values the group sync may use: none without `ldap_sync_memberof`; with
    /// the constraint, only those directly under one of the containers.
    pub fn sync_memberof_values(&self, memberof: &str) -> String {
        if !self.sync_memberof {
            return String::new();
        }
        if !self.sync_memberof_constraint {
            return memberof.to_string();
        }
        let containers: Vec<String> = self
            .containers
            .to_lowercase()
            .split(';')
            .map(String::from)
            .collect();
        memberof
            .split('\n')
            .filter(|member| {
                let lower = member.to_lowercase();
                lower
                    .split_once(',')
                    .is_some_and(|(_, container)| containers.iter().any(|known| known == container))
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// An entry's attributes in the order the server sent them (`ldap_get_entries()` keeps it;
/// `SearchEntry` is a map), values as text.
fn ordered(entry: ldap3::ResultEntry) -> Option<Vec<(String, Vec<String>)>> {
    let mut parts = entry.0.match_id(4)?.expect_constructed()?.into_iter();
    parts.next()?;
    let mut found = Vec::new();
    for attribute in parts.next()?.expect_constructed()? {
        let mut pair = attribute.expect_constructed()?.into_iter();
        let name = String::from_utf8_lossy(&pair.next()?.expect_primitive()?).into_owned();
        let values = pair
            .next()?
            .expect_constructed()?
            .into_iter()
            .filter_map(|value| value.expect_primitive())
            .map(|value| String::from_utf8_lossy(&value).into_owned())
            .collect();
        found.push((name, values));
    }
    Some(found)
}

/// Text for an XML element.
fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `logLdapError()`'s line: `LOG_ERR`, the message with the diagnostic and the error.
fn log((facility, ident): (Facility, &str), message: &str, diagnostic: &str, error: &str) {
    use ferrowall_model::syslog::Severity;
    let diagnostic = diagnostic.replace(['\n', '\r', '\t'], " ");
    ferrowall_model::syslog::log(
        facility,
        Severity::Error,
        ident,
        &format!("{message} [{diagnostic}; {error}]"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(settings: &str) -> Ldap {
        let doc = ferrowall_model::Document::parse(&format!("<authserver>{settings}</authserver>"))
            .unwrap();
        Ldap::from_server(&doc.root)
    }

    /// The connector logs as its caller's `openlog()` set: a login's `audit` (auth), a legacy
    /// page's `opnsense` (user), as the picker is.
    #[test]
    fn the_picker_logs_as_a_legacy_page() {
        use ferrowall_model::syslog::Facility;
        assert_eq!(server("").log_target(), (Facility::Auth, "audit"));
        let picker = Ldap::picker("127.0.0.1", "389", "TCP - Standard", "dc=x", "", "");
        assert_eq!(picker.log_target(), (Facility::User, "opnsense"));
    }

    /// `_authenticate()`: groups follow memberOf only when the properties are read, and the
    /// memberOf it passes is none without `ldap_sync_memberof`.
    #[test]
    fn groups_sync_as_php_decides() {
        let sync = "<ldap_sync_memberof>1</ldap_sync_memberof>";
        let read = "<ldap_read_properties>1</ldap_read_properties>";
        let create = "<ldap_sync_create_local_users>1</ldap_sync_create_local_users>";
        assert!(!server(sync).syncs_groups(), "memberOf unread");
        assert!(server(&format!("{sync}{read}")).syncs_groups());
        assert!(server(create).syncs_groups());
        assert_eq!(
            server(&format!("{create}{read}")).sync_memberof_values("cn=admins,ou=groups"),
            ""
        );
        assert_eq!(
            server(&format!("{sync}{read}")).sync_memberof_values("cn=admins,ou=groups"),
            "cn=admins,ou=groups"
        );
    }

    /// `ldap_escape($name, '', LDAP_ESCAPE_FILTER)`: `\`, `*`, `(`, `)` and NUL as `\xx`.
    #[test]
    fn a_username_is_escaped_in_the_ldap_filter() {
        assert_eq!(escape("*)(uid=*"), r"\2a\29\28uid=\2a");
        assert_eq!(escape("a\\b\0c"), r"a\5cb\00c");
        assert_eq!(escape("alice"), "alice");
        assert_eq!(user_filter("uid", "*", ""), r"(uid=\2a)");
        assert_eq!(
            user_filter("sAMAccountName", "bob", "memberOf=cn=vpn,dc=example,dc=org"),
            r"(&(samaccountname=bob)(memberOf=cn=vpn,dc=example,dc=org))"
        );
    }
}
