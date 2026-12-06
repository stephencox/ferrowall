//! The dashboard's CPU widget: `Diagnostics/Api/CpuUsageController.php` against the stock
//! answers recorded on the throwaway VM (`diagnostics_cpu_usage_`, golden: the CPU type by
//! its widget's lowercase path and by the snake one, and `limited`'s refusal), and its
//! stream relayed from configd (never recorded: it never ends).

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::Request;

use crate::lab::{lab_with, replay, sign_in, ROOT_PASSWORD};

#[tokio::test]
async fn cpu_answers_like_php() {
    let lab = lab_with(&[]);
    let checked = replay(&lab, |name| name.starts_with("diagnostics_cpu_usage_")).await;
    assert_eq!(checked, 3);
    // configd not answering: PHP's nulls, printed empty.
    lab.configd.answer(
        "system sysctl values hw.model,kern.smp.cpus,kern.smp.cores",
        "",
    );
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let answer = crate::lab::send(
        &lab.router,
        "GET",
        "/api/diagnostics/cpu_usage/getCPUType",
        &[("cookie", format!("ferrowall_session={session}"))],
        "",
    )
    .await;
    assert_eq!(answer.body, r#"[" ( cores,  threads)"]"#);
}

#[tokio::test]
async fn the_cpu_stream_relays_configd_as_events() {
    let lab = lab_with(&[]);
    let event = "event: message\ndata: {\"total\":3}\n\n";
    lab.configd.answer("system cpu stream '1'", event);
    let (session, _) = sign_in(&lab.router, "root", ROOT_PASSWORD).await;
    let request = Request::builder()
        .method("GET")
        .uri("/api/diagnostics/cpu_usage/stream")
        .header("host", "localhost")
        .header("cookie", format!("ferrowall_session={session}"))
        .body(Full::new(Bytes::new()))
        .unwrap();
    let response = lab
        .router
        .handle(request, "127.0.0.1:50000".parse().unwrap())
        .await;
    assert_eq!(response.status(), 200);
    let headers = response.headers().clone();
    assert_eq!(headers["content-type"], "text/event-stream;charset=UTF-8");
    assert_eq!(headers["cache-control"], "no-cache");
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8(body.to_vec()).unwrap().starts_with(event));
    assert!(lab
        .configd
        .sent()
        .contains(&"system cpu stream '1'".to_string()));
}
