//! Reporting: Health settings and maintenance, ported from the 26.7
//! `Diagnostics/Api/SystemhealthController` actions the graph reads in
//! `diag_live` do not cover: `get`/`set` (model `Diagnostics/SystemHealth.xml`,
//! through the model engine), `reconfigure`, `delRRD` and `exportAsCSV`.

use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use super::super::Request;
use crate::App;

const MODEL: &str = "OPNsense/Diagnostics/SystemHealth.xml";

fn spec() -> crate::ContainerSpec {
    crate::ContainerSpec { model: MODEL, name: "systemhealth", sections: None }
}

pub async fn answer(app: &App, request: &Request<'_>) -> Option<Response> {
    if (request.module, request.controller) != ("diagnostics", "systemhealth") {
        return None;
    }
    let action: String = request.action.chars().filter(|ch| *ch != '_').flat_map(char::to_lowercase).collect();
    let response = match action.as_str() {
        "get" => crate::container_get(app, &spec()).into_response(),
        "set" => {
            if request.is_get {
                Json(json!({"result": "failed"})).into_response()
            } else {
                crate::container_set(app, &spec(), request.body).await.into_response()
            }
        }
        "reconfigure" => Json(reconfigure(app, request.is_get).await).into_response(),
        "delrrd" => Json(del_rrd(app, request.is_get, request.arg(0)).await).into_response(),
        "exportascsv" => export_csv(app, request).await,
        _ => return None,
    };
    Some(response)
}

/// `reconfigureAction`: monitor configuration, then cron (the RRD collector).
async fn reconfigure(app: &App, is_get: bool) -> Value {
    if is_get {
        return json!({"status": "failed"});
    }
    let run = |event: &'static str| async move { crate::configd::run(&app.inner.configd_socket, event).await.unwrap_or_default().trim().to_string() };
    if run("interface monitor configure").await != "OK" {
        return json!({"status": "error reconfiguring monitor"});
    }
    let response = run("service restart cron").await;
    if response != "OK" {
        return json!({"status": "error restarting cron"});
    }
    json!({"status": response})
}

/// `delRRDAction`: flush one report (by file name) or all of them.
async fn del_rrd(app: &App, is_get: bool, report: Option<&str>) -> Value {
    if is_get {
        return json!({"status": "failed"});
    }
    let event = match report.filter(|report| !report.is_empty() && *report != "0") {
        Some(report) => format!("health flush '{}'", report.replace('\'', "'\\''")),
        None => "health flush *".to_string(),
    };
    let status = crate::configd::run(&app.inner.configd_socket, &event).await.unwrap_or_default().trim().to_string();
    if status != "OK" {
        return json!({"errorMessage": "failed to flush RRD data", "errorTitle": "An error occurred"});
    }
    json!({"status": status})
}

/// `exportAsCSVAction($rrd, $detail)`: the selected set as CSV, one row per
/// sample with `iso_time` and one column per series key.
async fn export_csv(app: &App, request: &Request<'_>) -> Response {
    let args = [request.arg(0).unwrap_or(""), request.arg(1).unwrap_or("-1")];
    let Some(response) = crate::diag_live::answer(app, true, "diagnostics", "systemhealth", "get_system_health", &args, request.uri).await else {
        return ().into_response();
    };
    let body = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap_or_default();
    let data: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let Some(series) = data["set"]["data"].as_array().filter(|series| !series.is_empty()) else {
        return ().into_response();
    };
    let keys: Vec<String> = series.iter().map(|item| item["key"].as_str().unwrap_or("").to_string()).collect();
    let length = series[0]["values"].as_array().map_or(0, Vec::len);
    let mut csv = String::new();
    csv.push_str(&std::iter::once("iso_time".to_string()).chain(keys.iter().cloned()).map(|cell| csv_cell(&cell)).collect::<Vec<_>>().join(","));
    csv.push('\n');
    for index in 0..length {
        let millis = series[0]["values"][index][0].as_f64().unwrap_or(0.0);
        let mut row = vec![iso_time((millis / 1000.0) as i64)];
        for item in series {
            row.push(match &item["values"][index][1] {
                Value::Null => String::new(),
                Value::String(text) => text.clone(),
                other => other.to_string(),
            });
        }
        csv.push_str(&row.iter().map(|cell| csv_cell(cell)).collect::<Vec<_>>().join(","));
        csv.push('\n');
    }
    ([(header::CONTENT_TYPE, "text/csv"), (header::CONTENT_DISPOSITION, "attachment; filename=export.csv")], csv).into_response()
}

fn csv_cell(text: &str) -> String {
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// PHP `date("c", $ts)` in UTC (the guest's time zone is Etc/UTC).
fn iso_time(seconds: i64) -> String {
    let days = seconds.div_euclid(86400);
    let rest = seconds.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}+00:00", rest / 3600, rest % 3600 / 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fake_configd, send, uuid_nonce};
    use opn_model::Model;

    fn make_app(config: &str, socket: Option<std::path::PathBuf>) -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("opn-lobby-health-{}", uuid_nonce()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.xml");
        std::fs::write(&path, config).unwrap();
        let model = Model::parse("<model><mount>//OPNsense/cron</mount><items/></model>").unwrap();
        let app = match socket {
            Some(socket) => App::with_socket(path.clone(), model, socket),
            None => App::new(path.clone(), model),
        };
        (app, path)
    }

    #[tokio::test]
    async fn reconfigure_runs_monitor_then_cron_and_stops_on_the_first_failure() {
        let (socket, seen, thread) = fake_configd(|_| "OK\n", 2);
        let (app, _) = make_app("<opnsense/>", Some(socket));
        assert_eq!(send(&app, "GET", "/api/diagnostics/systemhealth/reconfigure", "").await, json!({"status": "failed"}));
        assert_eq!(send(&app, "POST", "/api/diagnostics/systemhealth/reconfigure", "{}").await, json!({"status": "OK"}));
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["interface monitor configure", "service restart cron"]);

        let (socket, seen, thread) = fake_configd(|_| "Execute error", 1);
        let (app, _) = make_app("<opnsense/>", Some(socket));
        assert_eq!(send(&app, "POST", "/api/diagnostics/systemhealth/reconfigure", "{}").await, json!({"status": "error reconfiguring monitor"}));
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn del_rrd_flushes_one_report_or_all() {
        let (socket, seen, thread) = fake_configd(|_| "OK\n", 2);
        let (app, _) = make_app("<opnsense/>", Some(socket));
        assert_eq!(send(&app, "POST", "/api/diagnostics/systemhealth/del_rrd/system-processor.rrd", "{}").await, json!({"status": "OK"}));
        assert_eq!(send(&app, "POST", "/api/diagnostics/systemhealth/del_rrd", "{}").await, json!({"status": "OK"}));
        thread.join().unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["health flush 'system-processor.rrd'", "health flush *"]);
        assert_eq!(send(&app, "GET", "/api/diagnostics/systemhealth/del_rrd", "").await, json!({"status": "failed"}));
    }

    #[tokio::test]
    async fn settings_round_trip_through_the_model() {
        let (app, path) = make_app("<opnsense><system><hostname>fw</hostname></system></opnsense>", None);
        assert_eq!(send(&app, "GET", "/api/diagnostics/systemhealth/get", "").await, json!({"systemhealth": {"enabled": "1"}}));
        assert_eq!(send(&app, "POST", "/api/diagnostics/systemhealth/set", r#"{"systemhealth":{"enabled":"0"}}"#).await["result"], "saved");
        assert!(std::fs::read_to_string(&path).unwrap().contains("<enabled>0</enabled>"));
        assert_eq!(send(&app, "GET", "/api/diagnostics/systemhealth/get", "").await, json!({"systemhealth": {"enabled": "0"}}));
        let bad = send(&app, "POST", "/api/diagnostics/systemhealth/set", r#"{"systemhealth":{"enabled":"maybe"}}"#).await;
        assert_eq!(bad["result"], "failed", "{bad}");
    }

    #[test]
    fn iso_time_is_php_date_c_in_utc() {
        assert_eq!(iso_time(0), "1970-01-01T00:00:00+00:00");
        assert_eq!(iso_time(1794712285), "2026-11-15T03:11:25+00:00");
    }
}
