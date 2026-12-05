//! `controllers/OPNsense/Diagnostics/Api/PacketCaptureController.php`: Packet Capture, jobs
//! in `/tmp/captures` run by `interface capture`, with a capture's packets (`view`), what
//! configd knows of an address (`macInfo`), and the capture as configd archives it
//! (`download`).

use bytes::Bytes;
use serde_json::{json, Value};

use super::interface::{decoded, interface_names};
use super::jobs::{param, payload, Action, Jobs};
use crate::backend::configdp;
use crate::base::api_mutable_model_controller_base::ModelController;
use crate::mvc::router::{Call, Endpoints, Reply};
use crate::mvc::stream::Streamed;
use crate::php;

const MODEL: ModelController = ModelController {
    class: r"OPNsense\Diagnostics\PacketCapture",
    name: "packetcapture",
    save_requires_admin: false,
};

const JOBS: Jobs = Jobs {
    dir: "/tmp/captures",
    configd: "interface capture",
};

pub fn routes(api: &mut Endpoints) {
    let api_route = |api: &mut Endpoints, action: &str, handler: crate::mvc::router::Handler| {
        api.route("diagnostics", "packet_capture", action, handler);
    };
    api_route(api, "get", |call| Box::pin(MODEL.get(call)));
    api_route(api, "set", |call| {
        Box::pin(MODEL.edit(call, |edit| JOBS.set(edit)))
    });
    api_route(api, "start", |call| Box::pin(JOBS.command(call, "start")));
    api_route(api, "stop", |call| Box::pin(JOBS.command(call, "stop")));
    api_route(api, "remove", |call| Box::pin(JOBS.command(call, "remove")));
    api_route(api, "search_jobs", |call| Box::pin(JOBS.search_jobs(call)));
    api_route(api, "view", view);
    api_route(api, "mac_info", mac_info);
    api_route(api, "download", download);
}

/// `viewAction($jobid, $detail = 'normal')`: the packets, each interface with its name.
fn view(call: Call) -> Action {
    Box::pin(async move {
        let detail = call
            .route
            .params
            .get(1)
            .cloned()
            .unwrap_or_else(|| "normal".into());
        let action = configdp("interface capture view", &[&param(&call, 0), &detail]);
        let mut result = payload(decoded(&call, &action).await);
        if !php::empty(result.get("interfaces")) {
            let names = interface_names(&call).await;
            let named = |key: &str| {
                names
                    .get(key)
                    .filter(|name| !php::empty_text(name))
                    .cloned()
                    .unwrap_or_default()
            };
            match &mut result["interfaces"] {
                Value::Object(interfaces) => {
                    for (key, data) in interfaces.iter_mut() {
                        if let Value::Object(data) = data {
                            data.insert("name".into(), json!(named(key)));
                        }
                    }
                }
                Value::Array(interfaces) => {
                    for (key, data) in interfaces.iter_mut().enumerate() {
                        if let Value::Object(data) = data {
                            data.insert("name".into(), json!(named(&key.to_string())));
                        }
                    }
                }
                _ => {}
            }
        }
        Reply::from_php(Some(result))
    })
}

/// `macInfoAction($macaddr)`.
fn mac_info(call: Call) -> Action {
    Box::pin(async move {
        let action = configdp("interface capture macinfo", &[&param(&call, 0)]);
        Reply::from_php(Some(payload(decoded(&call, &action).await)))
    })
}

/// `downloadAction($jobid)`: the file configd's archive names, and nothing else; no answer
/// when configd names none (or it can't be read).
fn download(call: Call) -> Action {
    Box::pin(async move {
        let action = configdp("interface capture archive", &[&param(&call, 0)]);
        let found = decoded(&call, &action).await;
        if php::empty(Some(&found)) || php::empty(found.get("filename")) {
            return Reply::from_php(None);
        }
        let filename = php::string(&found["filename"]);
        let Some((length, chunks)) = stream_file(&filename).await else {
            return Reply::from_php(None);
        };
        let basename = std::path::Path::new(&filename)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        Reply::Stream(Streamed {
            headers: vec![
                ("content-type", "application/octet-stream".into()),
                (
                    "content-disposition",
                    format!("attachment; filename={basename}"),
                ),
                ("content-length", length.to_string()),
                ("pragma", "no-cache".into()),
                ("expires", "0".into()),
            ],
            chunks,
        })
    })
}

/// The most a capture's piece holds as it is sent.
const CHUNK: usize = 64 * 1024;

/// A file sent as it is read, a piece at a time: its length and its pieces, or `None` when
/// it can't be opened.
async fn stream_file(path: &str) -> Option<(u64, tokio::sync::mpsc::Receiver<Bytes>)> {
    use std::io::Read;
    let path = path.to_string();
    let opened = tokio::task::spawn_blocking(move || {
        let file = std::fs::File::open(path)?;
        let length = file.metadata()?.len();
        Ok::<_, std::io::Error>((file, length))
    })
    .await
    .ok()?
    .ok()?;
    let (mut file, length) = opened;
    let (sender, chunks) = tokio::sync::mpsc::channel(4);
    tokio::task::spawn_blocking(move || {
        let mut buffer = vec![0u8; CHUNK];
        loop {
            match file.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    let piece = Bytes::copy_from_slice(&buffer[..read]);
                    if sender.blocking_send(piece).is_err() {
                        break;
                    }
                }
            }
        }
    });
    Some((length, chunks))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A capture is sent as it is read, a piece at a time (`setContent(fopen(…), true)`),
    /// never held whole.
    #[tokio::test]
    async fn a_capture_is_streamed_in_pieces() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("capture.zip");
        let content: Vec<u8> = (0..200 * 1024).map(|at| (at % 251) as u8).collect();
        std::fs::write(&path, &content).unwrap();
        let (length, mut chunks) = stream_file(path.to_str().unwrap()).await.unwrap();
        assert_eq!(length, content.len() as u64);
        let mut received = Vec::new();
        let mut pieces = 0;
        while let Some(chunk) = chunks.recv().await {
            assert!(chunk.len() <= CHUNK, "{}", chunk.len());
            received.extend_from_slice(&chunk);
            pieces += 1;
        }
        assert!(pieces > 1);
        assert_eq!(received, content);
    }

    #[tokio::test]
    async fn a_missing_capture_is_nothing() {
        assert!(stream_file("/nonexistent/capture.zip").await.is_none());
    }
}
