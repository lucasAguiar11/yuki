use std::{
    convert::Infallible,
    io,
    sync::{Arc, Mutex},
};

use chrono::{DateTime, Local};
use http_body_util::{BodyExt as _, Full};
use hyper::{
    body::{Bytes, Incoming},
    header::CONTENT_TYPE,
    server::conn::http1,
    service::service_fn,
    Request, Response, StatusCode,
};
use hyper_util::rt::TokioIo;
use tokio::{
    net::TcpListener,
    runtime::Handle,
    sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender},
};

use crate::reply::{fill, Reply};

/// Bodies are kept up to this many bytes; the rest is read and dropped.
pub const MAX_BODY: usize = 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Received {
    pub method: String,
    /// Path and query, as sent.
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub truncated: bool,
    pub at: DateTime<Local>,
}

/// Bind `127.0.0.1:<free port>` and answer every request with `reply` as it
/// is at that moment. Dropping the receiver closes the listener and open
/// connections.
pub fn listen(
    rt: &Handle,
    reply: Arc<Mutex<Reply>>,
) -> io::Result<(u16, UnboundedReceiver<Received>)> {
    let std = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    std.set_nonblocking(true)?;
    let port = std.local_addr()?.port();
    let tcp = {
        let _guard = rt.enter();
        TcpListener::from_std(std)?
    };
    let (tx, rx) = unbounded_channel();
    rt.spawn(async move {
        loop {
            let stream = tokio::select! {
                _ = tx.closed() => return,
                r = tcp.accept() => match r {
                    Ok((s, _)) => s,
                    Err(_) => continue,
                },
            };
            let (tx, reply) = (tx.clone(), reply.clone());
            tokio::spawn(async move {
                let conn = http1::Builder::new().serve_connection(
                    TokioIo::new(stream),
                    service_fn(|req| record(req, tx.clone(), reply.clone())),
                );
                tokio::select! {
                    _ = conn => {}
                    _ = tx.closed() => {}
                }
            });
        }
    });
    Ok((port, rx))
}

async fn record(
    req: Request<Incoming>,
    tx: UnboundedSender<Received>,
    reply: Arc<Mutex<Reply>>,
) -> Result<Response<Full<Bytes>>, Infallible> {
    let (parts, mut body) = req.into_parts();
    let mut kept = Vec::new();
    let mut truncated = false;
    // Read to the end even past the cap: answering mid-upload resets the caller.
    while let Some(Ok(frame)) = body.frame().await {
        if let Ok(data) = frame.into_data() {
            let room = MAX_BODY - kept.len();
            truncated |= data.len() > room;
            kept.extend_from_slice(&data[..data.len().min(room)]);
        }
    }
    let got = Received {
        method: parts.method.to_string(),
        target: parts
            .uri
            .path_and_query()
            .map_or_else(|| parts.uri.to_string(), |p| p.to_string()),
        headers: parts
            .headers
            .iter()
            .map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into()))
            .collect(),
        body: kept,
        truncated,
        at: Local::now(),
    };
    let (status, body) = {
        let reply = reply.lock().unwrap_or_else(|e| e.into_inner());
        (reply.status, fill(&reply.body, &got))
    };
    let _ = tx.send(got);
    let ct = match body.as_str() {
        "" => None,
        b if serde_json::from_str::<serde_json::Value>(b).is_ok() => Some("application/json"),
        _ => Some("text/plain; charset=utf-8"),
    };
    let mut res = Response::new(Full::new(Bytes::from(body)));
    *res.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
    if let Some(ct) = ct {
        res.headers_mut()
            .insert(CONTENT_TYPE, ct.parse().expect("static"));
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn post(port: u16, path: &str, body: Vec<u8>) -> String {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        s.write_all(head.as_bytes()).await.unwrap();
        s.write_all(&body).await.unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        out
    }

    #[tokio::test]
    async fn receives_and_answers_200() {
        let (port, mut rx) = listen(&Handle::current(), Default::default()).unwrap();
        let reply = post(port, "/hook?x=1", br#"{"a":1}"#.to_vec()).await;
        assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
        let got = rx.recv().await.unwrap();
        assert_eq!(got.method, "POST");
        assert_eq!(got.target, "/hook?x=1");
        assert_eq!(got.body, br#"{"a":1}"#);
        assert!(!got.truncated);
        assert!(got
            .headers
            .iter()
            .any(|(k, v)| k == "content-type" && v == "application/json"));
    }

    #[tokio::test]
    async fn cuts_body_over_limit() {
        let (port, mut rx) = listen(&Handle::current(), Default::default()).unwrap();
        let reply = post(port, "/", vec![b'a'; 2 * MAX_BODY]).await;
        assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
        let got = rx.recv().await.unwrap();
        assert_eq!(got.body.len(), MAX_BODY);
        assert!(got.truncated);
    }

    #[tokio::test]
    async fn dropping_the_receiver_stops_listening() {
        let (port, rx) = listen(&Handle::current(), Default::default()).unwrap();
        drop(rx);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_err());
    }

    #[tokio::test]
    async fn answers_the_configured_reply() {
        let reply = Arc::new(Mutex::new(Reply {
            status: 202,
            body: r#"{"challenge":"{{body.challenge}}"}"#.into(),
        }));
        let (port, _rx) = listen(&Handle::current(), reply).unwrap();
        let out = post(port, "/", br#"{"challenge":"abc"}"#.to_vec()).await;
        assert!(out.starts_with("HTTP/1.1 202"), "{out}");
        assert!(out.contains("content-type: application/json"), "{out}");
        assert!(out.ends_with(r#"{"challenge":"abc"}"#), "{out}");
    }
}
