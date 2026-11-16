//! `CaptivePortal\Api\AccessController` (26.7): the client API a portal page
//! calls (`status`, `api`, `logon`, `logoff`). Its `beforeExecuteRoute`
//! replaces the API authentication (no session, no CSRF) and only adds the
//! CORS headers. The zone comes from the `zoneid` request header (the URL
//! argument is accepted for backwards compatibility and ignored); the
//! client is `REMOTE_ADDR`, or `X-Forwarded-For` when the request comes
//! from 127.x (the zone's lighttpd proxies to the API).

use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use opn_model::{Document, Element};
use serde_json::{json, Map, Value};

use crate::App;

/// What the controller reads from the request.
pub struct Access<'a> {
    pub method: &'a Method,
    pub headers: &'a HeaderMap,
    pub client: Option<std::net::IpAddr>,
    pub body: Option<&'a Value>,
}

impl Access<'_> {
    /// `$this->request->getHeader($name)`: "" when missing.
    fn header(&self, name: &str) -> String {
        self.headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or("").to_string()
    }

    /// `getClientIp()`.
    fn client_ip(&self) -> String {
        let address = self.client.map(|ip| ip.to_string()).unwrap_or_default();
        let forwarded = self.header("x-forwarded-for");
        if !forwarded.is_empty() && address.split('.').next() == Some("127") {
            forwarded
        } else {
            address
        }
    }

    /// `$this->request->getPost($name)`.
    fn post(&self, name: &str) -> Option<String> {
        match self.body?.get(name)? {
            Value::String(text) => Some(text.clone()),
            Value::Null => None,
            other => Some(other.to_string()),
        }
    }
}

pub async fn answer(app: &App, action: &str, request: &Access<'_>) -> Response {
    let mut session = Session { app, request, arp: None };
    let mut response = match action {
        "status" => match *request.method {
            Method::OPTIONS => json_reply(StatusCode::OK, json!([])),
            Method::GET | Method::POST => {
                let zone = request.header("zoneid");
                json_reply(StatusCode::OK, Value::Object(session.client_session(&zone).await))
            }
            // the action returns nothing: an empty text/html body
            _ => ([(header::CONTENT_TYPE, "text/html; charset=UTF-8")], "").into_response(),
        },
        "api" => session.api().await,
        "logon" => json_reply(StatusCode::OK, session.logon().await),
        "logoff" => json_reply(StatusCode::OK, session.logoff().await),
        _ => return (StatusCode::NOT_FOUND, [(header::CONTENT_TYPE, "application/json;charset=utf-8")], json!({"errorMessage": "Endpoint not found"}).to_string()).into_response(),
    };
    let headers = response.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*".parse().expect("header"));
    headers.insert(header::ACCESS_CONTROL_ALLOW_METHODS, "OPTIONS, GET, POST".parse().expect("header"));
    response
}

fn json_reply(status: StatusCode, value: Value) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json; charset=UTF-8")], value.to_string()).into_response()
}

struct Session<'a> {
    app: &'a App,
    request: &'a Access<'a>,
    /// `$this->arp`, filled once from `hostwatch dump`.
    arp: Option<Vec<(String, String)>>,
}

impl Session<'_> {
    async fn configd(&self, event: &str) -> String {
        crate::configd::run(&self.app.inner.configd_socket, event).await.unwrap_or_default()
    }

    /// `clientSession($zoneid)`.
    async fn client_session(&mut self, zoneid: &str) -> Map<String, Value> {
        let listed = self.configd(&crate::areas::configdp("captiveportal list_clients", &[zoneid])).await;
        let client_ip = self.request.client_ip();
        // json_decode(..., true); `foreach` walks a list or an object alike
        let clients: Vec<Value> = match serde_json::from_str::<Value>(listed.trim()) {
            Ok(Value::Array(list)) => list,
            Ok(Value::Object(map)) => map.into_iter().map(|(_, client)| client).collect(),
            _ => Vec::new(),
        };
        for client in clients {
            let Value::Object(mut client) = client else { continue };
            let known = client.get("ipAddresses").and_then(Value::as_array).is_some_and(|addresses| addresses.iter().any(|address| php_loose_eq(address, &client_ip)));
            if known {
                client.insert("clientState".into(), json!("AUTHORIZED"));
                return client;
            }
        }
        let mut result = Map::new();
        result.insert("clientState".into(), json!("NOT_AUTHORIZED"));
        result.insert("ipAddress".into(), json!(client_ip));
        let document = crate::load_config(self.app).ok();
        let zone = document.as_ref().and_then(|document| zone_by_id(document, zoneid));
        if zone.as_ref().is_some_and(|zone| text(zone, "extendedPreAuthData") == "1") {
            if let Some(mac) = self.client_mac(&client_ip).await.filter(|mac| !php_empty(mac)) {
                result.insert("macAddress".into(), json!(mac));
            }
        }
        let open = zone.as_ref().is_some_and(|zone| text(zone, "authservers").trim().is_empty());
        result.insert("authType".into(), json!(if open { "none" } else { "normal" }));
        result
    }

    /// `getClientMac($ip)`: `hostwatch dump` rows keyed by their third column
    /// (as PHP keys them), the second column without an IPv6 scope.
    async fn client_mac(&mut self, ip: &str) -> Option<String> {
        if self.arp.as_ref().is_none_or(Vec::is_empty) {
            let dump = self.configd("hostwatch dump").await;
            let mut arp = Vec::new();
            if let Ok(data) = serde_json::from_str::<Value>(dump.trim()) {
                for row in data.get("rows").and_then(Value::as_array).cloned().unwrap_or_default() {
                    let cell = |index: usize| row.get(index).map(crate::areas::value_text).unwrap_or_default();
                    let value = cell(1).split('%').next().unwrap_or("").to_string();
                    let key = cell(2);
                    match arp.iter_mut().find(|(known, _): &&mut (String, String)| *known == key) {
                        Some(slot) => slot.1 = value,
                        None => arp.push((key, value)),
                    }
                }
            }
            self.arp = Some(arp);
        }
        self.arp.as_ref()?.iter().find(|(key, _)| key == ip).map(|(_, value)| value.clone())
    }

    /// `apiAction()` (RFC 8908 status object).
    async fn api(&mut self) -> Response {
        let accept = self.request.header("accept");
        if *self.request.method == Method::GET && accept == "application/captive+json" {
            let zone_id = self.request.header("zoneid");
            let host = self.request.header("x-forwarded-host");
            if !zone_id.is_empty() && !host.is_empty() {
                let mut result = Map::new();
                let session = self.client_session(&zone_id).await;
                let captive = session.get("clientState").and_then(Value::as_str) != Some("AUTHORIZED");
                let zone = crate::load_config(self.app).ok().and_then(|document| zone_by_id(&document, &zone_id));
                let start = session.get("startTime").filter(|value| !php_empty(&crate::areas::value_text(value)));
                if let (Some(zone), Some(start)) = (zone, start) {
                    let start = php_int(start);
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs() as i64).unwrap_or(0);
                    let passed = now - start;
                    let mut remaining = Vec::new();
                    let hard = text(&zone, "hardtimeout");
                    if !hard.is_empty() {
                        let timeout = php_int(&json!(hard)) * 60;
                        if passed < timeout {
                            remaining.push(timeout - passed);
                        }
                    }
                    if let Some(timeout) = session.get("acc_session_timeout").filter(|value| !php_empty(&crate::areas::value_text(value))) {
                        let timeout = php_int(timeout);
                        if passed < timeout {
                            remaining.push(timeout - passed);
                        }
                    }
                    if let Some(min) = remaining.into_iter().min() {
                        result.insert("seconds-remaining".into(), json!(min));
                    }
                }
                result.insert("captive".into(), json!(captive));
                result.insert("user-portal-url".into(), json!(format!("https://{host}/index.html")));
                return (StatusCode::OK, [(header::CACHE_CONTROL, "private"), (header::CONTENT_TYPE, "application/captive+json")], Value::Object(result).to_string()).into_response();
            }
        }
        json_reply(StatusCode::BAD_REQUEST, json!({"status": 400, "message": "Bad request"}))
    }

    /// `logonAction()`.
    async fn logon(&mut self) -> Value {
        let client_ip = self.request.client_ip();
        if *self.request.method == Method::OPTIONS {
            return json!([]);
        }
        let unknown = json!({"clientState": "UNKNOWN", "ipAddress": client_ip});
        if *self.request.method != Method::POST {
            return unknown;
        }
        let zoneid = self.request.header("zoneid");
        // getPost("user", "striptags")
        let mut username = self.request.post("user").map(|user| strip_tags(&user)).unwrap_or_default();
        let Ok(document) = crate::load_config(self.app) else { return unknown };
        let Some(zone) = zone_by_id(&document, &zoneid) else { return unknown };
        let mut server_name = String::new();
        let mut properties: Option<Vec<(String, Value)>> = None;
        let authenticated = if !text(&zone, "authservers").trim().is_empty() {
            let mut authenticated = false;
            let password = self.request.post("password").unwrap_or_default();
            for name in text(&zone, "authservers").split(',') {
                server_name = name.to_string();
                let mac = self.client_mac(&client_ip).await;
                let Some(outcome) = crate::areas::portal_authenticate(&document, name.trim(), &username, &password, mac.as_deref()) else { continue };
                authenticated = outcome.0;
                properties = Some(outcome.1);
                let enforce = text(&zone, "authEnforceGroup");
                if authenticated && !enforce.is_empty() {
                    authenticated = crate::areas::portal_group_allowed(&document, name.trim(), &username, &enforce);
                }
                if authenticated {
                    break;
                }
            }
            authenticated
        } else {
            username = format!("anonymous@{client_ip}");
            true
        };
        if !authenticated {
            return json!({"clientState": "NOT_AUTHORIZED", "ipAddress": client_ip});
        }
        let zone_number = text(&zone, "zoneid");
        let session = self.client_session(&zone_number).await;
        if session.get("clientState").and_then(Value::as_str) == Some("AUTHORIZED") {
            return Value::Object(session);
        }
        let allowed = self.configd(&crate::areas::configdp("captiveportal allow", &[&zone_number, &username, &client_ip, &server_name])).await;
        let Some(granted) = serde_json::from_str::<Value>(allowed.trim()).ok().filter(|value| !value.is_null() && value != &json!([]) && value != &json!({})) else {
            return unknown;
        };
        if let (Some(session_id), Some(properties)) = (granted.get("sessionId"), properties.as_ref()) {
            let timeout = properties.iter().find(|(key, _)| key == "session_timeout").map(|(_, value)| value);
            if timeout.is_some() || text(&zone, "alwaysSendAccountingReqs") == "1" {
                let interim = properties.iter().find(|(key, _)| key == "Acct-Interim-Interval").map(|(_, value)| crate::areas::value_text(value)).unwrap_or_default();
                let timeout = timeout.map(crate::areas::value_text).unwrap_or_default();
                let event = crate::areas::configdp("captiveportal set session_restrictions", &[&zone_number, &crate::areas::value_text(session_id), &timeout, &interim]);
                self.configd(&event).await;
            }
        }
        crate::areas::system_php_floats(granted)
    }

    /// `logoffAction()`.
    async fn logoff(&mut self) -> Value {
        let result = json!({"clientState": "UNKNOWN", "ipAddress": self.request.client_ip()});
        if *self.request.method == Method::OPTIONS {
            return json!([]);
        }
        if *self.request.method != Method::POST {
            return result;
        }
        let zoneid = self.request.header("zoneid");
        let session = self.client_session(&zoneid).await;
        let via = session.get("authenticated_via").map(crate::areas::value_text).unwrap_or_default();
        if session.get("clientState").and_then(Value::as_str) == Some("AUTHORIZED") && via != "---ip---" && via != "---mac---" {
            let session_id = session.get("sessionId").map(crate::areas::value_text).unwrap_or_default();
            let status = self.configd(&crate::areas::configdp("captiveportal disconnect", &[&session_id, "User-Request"])).await;
            if let Some(status) = serde_json::from_str::<Value>(status.trim()).ok().filter(|value| !value.is_null() && value != &json!([]) && value != &json!({})) {
                return crate::areas::system_php_floats(status);
            }
        }
        result
    }
}

/// `CaptivePortal::getByZoneID($zoneid)`: `$zoneid === (string)$zone->zoneid`.
fn zone_by_id(document: &Document, zoneid: &str) -> Option<Element> {
    let zones = document.root.child("OPNsense")?.child("captiveportal")?.child("zones")?;
    zones.children_named("zone").find(|zone| text(zone, "zoneid") == zoneid).cloned()
}

fn text(element: &Element, name: &str) -> String {
    element.child(name).map(Element::text).unwrap_or_default()
}

fn php_empty(value: &str) -> bool {
    value.is_empty() || value == "0"
}

/// `(int)$value` of a JSON number or numeric string.
fn php_int(value: &Value) -> i64 {
    match value {
        Value::Number(number) => number.as_i64().unwrap_or_else(|| number.as_f64().map(|float| float as i64).unwrap_or(0)),
        Value::String(text) => text.trim().parse::<f64>().map(|float| float as i64).unwrap_or(0),
        Value::Bool(flag) => i64::from(*flag),
        _ => 0,
    }
}

/// `in_array($ip, $list)` (loose): strings compare as strings.
fn php_loose_eq(value: &Value, ip: &str) -> bool {
    match value {
        Value::String(text) => text == ip,
        other => crate::areas::value_text(other) == ip,
    }
}

fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for ch in text.chars() {
        match ch {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::tests::{body_json, fake_configd};
    use serde_json::{json, Value};
    use tower::ServiceExt;

    /// A zone as the CaptivePortal model stores it (zoneid 0 open, 1 local database + hard timeout).
    const ZONES: &str = r#"<opnsense><system><user><name>alice</name><uid>2000</uid><password>$6$nosuchhash</password></user><group><name>staff</name><gid>2001</gid><member>2000</member></group></system>
        <OPNsense><captiveportal version="1.0.5"><zones>
          <zone uuid="3c1b5ab0-3f5f-4b6c-9f8a-0a1b2c3d4e5f"><enabled>1</enabled><zoneid>0</zoneid><interfaces>lan</interfaces><authservers/><hardtimeout/><extendedPreAuthData>1</extendedPreAuthData><alwaysSendAccountingReqs>0</alwaysSendAccountingReqs><authEnforceGroup/></zone>
          <zone uuid="4d2c6bc1-4060-4c7d-8a9b-1b2c3d4e5f60"><enabled>1</enabled><zoneid>1</zoneid><interfaces>lan</interfaces><authservers>Local Database</authservers><hardtimeout>60</hardtimeout><extendedPreAuthData>0</extendedPreAuthData><authEnforceGroup/></zone>
        </zones><templates/></captiveportal></OPNsense></opnsense>"#;

    /// `listClients.py` / `allow.py` / `disconnect.py` output shapes (lib/db.py).
    fn reply(event: &str) -> &'static str {
        match event {
            "captiveportal list_clients '0'" => "[]",
            "captiveportal list_clients '1'" => r#"[{"zoneid": 1, "sessionId": "c2Vzc2lvbi1vbmU=", "authenticated_via": "Local Database", "userName": "alice", "startTime": 1794740000.25, "ipAddress": "10.1.1.7", "macAddress": "52:54:00:aa:bb:cc", "packets_in": 10, "packets_out": 12, "bytes_in": 1500, "bytes_out": 900, "last_accessed": 1794740100, "acc_session_timeout": null, "ipAddresses": ["10.1.1.7"]}]"#,
            "captiveportal allow '0' 'anonymous@10.1.1.5' '10.1.1.5' ''" => r#"{"zoneid": "0", "authenticated_via": "", "userName": "anonymous@10.1.1.5", "ipAddress": "10.1.1.5", "macAddress": null, "startTime": 1794740200.5, "sessionId": "c2Vzc2lvbi10d28=", "clientState": "AUTHORIZED"}"#,
            "captiveportal disconnect 'c2Vzc2lvbi1vbmU=' 'User-Request'" => r#"{"zoneid": 1, "sessionid": "c2Vzc2lvbi1vbmU=", "authenticated_via": "Local Database", "username": "alice", "ip_address": "10.1.1.7", "mac_address": "52:54:00:aa:bb:cc", "created": 1794740000.25, "deleted": 0, "terminateCause": "User-Request"}"#,
            "hostwatch dump" => r#"{"rows": [["vtnet0", "10.1.1.5", "52:54:00:12:34:99"]]}"#,
            _ => "Execute error",
        }
    }

    async fn call(app: &crate::App, method: &str, uri: &str, headers: &[(&str, &str)], body: &str) -> (u16, Option<String>, String) {
        let mut builder = axum::http::Request::builder().method(method).uri(uri);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let mut request = builder.body(axum::body::Body::from(body.to_string())).unwrap();
        request.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 41000))));
        let response = app.clone().router().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        assert_eq!(response.headers().get("access-control-allow-origin").and_then(|v| v.to_str().ok()), if status == 404 { None } else { Some("*") }, "{uri}");
        let kind = response.headers().get("content-type").and_then(|v| v.to_str().ok()).map(str::to_string);
        let bytes = http_body_util::BodyExt::collect(response.into_body()).await.unwrap().to_bytes();
        (status, kind, String::from_utf8_lossy(&bytes).to_string())
    }

    fn enforced(config: &str, socket: std::path::PathBuf) -> (crate::App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("opn-portal-{}", crate::tests::uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.xml"), config).unwrap();
        let model = opn_model::Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap();
        (crate::App::enforced(dir.join("config.xml"), model, socket, None), dir)
    }

    #[tokio::test]
    async fn without_zones_the_api_answers_like_the_guest() {
        // replies captured from the 26.7 guest (captive portal not configured)
        let (app, dir) = enforced("<opnsense/>", std::env::temp_dir().join("opn-no-configd.sock"));
        let json = |text: &str| serde_json::from_str::<Value>(text).unwrap();
        let (status, kind, body) = call(&app, "GET", "/api/captiveportal/access/status", &[], "").await;
        assert_eq!((status, kind.as_deref()), (200, Some("application/json; charset=UTF-8")));
        assert_eq!(json(&body), json!({"clientState": "NOT_AUTHORIZED", "ipAddress": "127.0.0.1", "authType": "normal"}));
        let (_, _, body) = call(&app, "POST", "/api/captiveportal/access/status/5", &[("x-forwarded-for", "10.9.9.9")], "a=1").await;
        assert_eq!(json(&body)["ipAddress"], "10.9.9.9", "X-Forwarded-For from a local proxy");
        assert_eq!(call(&app, "OPTIONS", "/api/captiveportal/access/status", &[], "").await.2, "[]");
        let unknown = json!({"clientState": "UNKNOWN", "ipAddress": "127.0.0.1"});
        assert_eq!(json(&call(&app, "POST", "/api/captiveportal/access/logon", &[("content-type", "application/x-www-form-urlencoded")], "user=bob&password=x").await.2), unknown);
        assert_eq!(json(&call(&app, "GET", "/api/captiveportal/access/logon", &[], "").await.2), unknown);
        assert_eq!(json(&call(&app, "POST", "/api/captive_portal/access/logoff", &[], "a=1").await.2), unknown);
        assert_eq!(json(&call(&app, "GET", "/api/captiveportal/access/logoff", &[], "").await.2), unknown);
        let (status, _, body) = call(&app, "GET", "/api/captiveportal/access/api", &[], "").await;
        assert_eq!((status, json(&body)), (400, json!({"status": 400, "message": "Bad request"})));
        let (status, _, _) = call(&app, "GET", "/api/captiveportal/access/api", &[("accept", "application/captive+json"), ("zoneid", "0")], "").await;
        assert_eq!(status, 400, "no X-Forwarded-Host: not proxied");
        let (status, kind, body) = call(&app, "GET", "/api/captiveportal/access/api", &[("accept", "application/captive+json"), ("zoneid", "0"), ("x-forwarded-host", "portal.example")], "").await;
        assert_eq!((status, kind.as_deref()), (200, Some("application/captive+json")));
        assert_eq!(body, r#"{"captive":true,"user-portal-url":"https://portal.example/index.html"}"#);
        let (status, kind, body) = call(&app, "PUT", "/api/captiveportal/access/status", &[], "").await;
        assert_eq!((status, kind.as_deref(), body.as_str()), (200, Some("text/html; charset=UTF-8"), ""));
        let (status, _, body) = call(&app, "POST", "/api/captiveportal/access/nonexistent", &[], "a=1").await;
        assert_eq!((status, json(&body)), (404, json!({"errorMessage": "Endpoint not found"})));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn logon_status_logoff_follow_the_zone_and_configd() {
        let (socket, seen, thread) = fake_configd(reply, 10);
        let (app, dir) = enforced(ZONES, socket);
        let json = |text: &str| serde_json::from_str::<Value>(text).unwrap();
        let proxied = [("x-forwarded-for", "10.1.1.5"), ("zoneid", "0")];
        // open zone 0: unknown client, MAC from hostwatch (keyed as PHP keys it: none found), authType none
        let status = json(&call(&app, "GET", "/api/captiveportal/access/status", &proxied, "").await.2);
        assert_eq!(status, json!({"clientState": "NOT_AUTHORIZED", "ipAddress": "10.1.1.5", "authType": "none"}));
        // logon without authenticators: anonymous@ip is allowed and the allow.py session returned
        let logon = json(&call(&app, "POST", "/api/captiveportal/access/logon", &[("x-forwarded-for", "10.1.1.5"), ("zoneid", "0"), ("content-type", "application/x-www-form-urlencoded")], "user=ignored").await.2);
        assert_eq!(logon["clientState"], "AUTHORIZED", "{logon}");
        assert_eq!(logon["userName"], "anonymous@10.1.1.5");
        assert_eq!(logon["startTime"], json!(1794740200.5));
        // zone 1 (Local Database): a known client is AUTHORIZED, with the record as listed
        let known = [("x-forwarded-for", "10.1.1.7"), ("zoneid", "1")];
        let status = json(&call(&app, "POST", "/api/captiveportal/access/status", &known, "a=1").await.2);
        assert_eq!(status["clientState"], "AUTHORIZED");
        assert_eq!(status["sessionId"], "c2Vzc2lvbi1vbmU=");
        let keys: Vec<&String> = status.as_object().unwrap().keys().collect();
        assert_eq!(keys.last().unwrap().as_str(), "clientState", "appended after the listed fields");
        // a wrong password is denied without asking configd to allow
        let denied = json(&call(&app, "POST", "/api/captiveportal/access/logon", &[("x-forwarded-for", "10.1.1.8"), ("zoneid", "1"), ("content-type", "application/x-www-form-urlencoded")], "user=alice&password=wrong").await.2);
        assert_eq!(denied, json!({"clientState": "NOT_AUTHORIZED", "ipAddress": "10.1.1.8"}));
        // RFC 8908 for the authorized client: hard timeout 60 min from its start
        let api = json(&call(&app, "GET", "/api/captiveportal/access/api", &[("x-forwarded-for", "10.1.1.7"), ("zoneid", "1"), ("x-forwarded-host", "p.example"), ("accept", "application/captive+json")], "").await.2);
        assert_eq!(api["captive"], false, "{api}");
        assert!(api.get("seconds-remaining").is_none() || api["seconds-remaining"].as_i64().unwrap() <= 3600, "{api}");
        // logoff disconnects the session and returns disconnect.py's record
        let logoff = json(&call(&app, "POST", "/api/captiveportal/access/logoff", &known, "a=1").await.2);
        assert_eq!(logoff["terminateCause"], "User-Request", "{logoff}");
        thread.join().unwrap();
        let events = seen.lock().unwrap().clone();
        // a new controller (empty `$this->arp`) per request: every MAC lookup dumps hostwatch again
        assert_eq!(
            events,
            [
                "captiveportal list_clients '0'",
                "hostwatch dump",
                "captiveportal list_clients '0'",
                "hostwatch dump",
                "captiveportal allow '0' 'anonymous@10.1.1.5' '10.1.1.5' ''",
                "captiveportal list_clients '1'",
                "hostwatch dump",
                "captiveportal list_clients '1'",
                "captiveportal list_clients '1'",
                "captiveportal disconnect 'c2Vzc2lvbi1vbmU=' 'User-Request'",
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn decoded_values_survive_as_php_reencodes_them() {
        assert_eq!(crate::areas::system_php_floats(json!({"a": 2.0})), json!({"a": 2}));
        let _ = body_json;
    }
}
