use std::time::Duration;

use crate::Received;

/// Whether a received header goes along when the request is sent again
/// (replay, cURL, save): not per-hop ones, nor what the tunnel added.
pub fn kept_header(name: &str) -> bool {
    !matches!(
        name,
        "host"
            | "content-length"
            | "connection"
            | "keep-alive"
            | "transfer-encoding"
            | "upgrade"
            | "accept-encoding"
    ) && !name.starts_with("x-forwarded-")
}

/// Send `r` again to `base` + its path and query: same method, headers and
/// body. A raw forward (say, to your local server): no environment, auth or
/// history. Returns the status the target answered.
pub async fn replay(base: &str, r: &Received) -> Result<u16, String> {
    let url = format!("{}{}", base.trim().trim_end_matches('/'), r.target);
    let method = reqwest::Method::from_bytes(r.method.as_bytes()).map_err(|e| e.to_string())?;
    let mut req = reqwest::Client::new()
        .request(method, url)
        .timeout(Duration::from_secs(30))
        .body(r.body.clone());
    for (k, v) in r.headers.iter().filter(|(k, _)| kept_header(k)) {
        req = req.header(k, v);
    }
    let res = req.send().await.map_err(|e| e.to_string())?;
    Ok(res.status().as_u16())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{listen, Reply};
    use std::sync::{Arc, Mutex};
    use tokio::runtime::Handle;

    #[tokio::test]
    async fn sends_the_same_request_to_the_new_base() {
        let reply = Arc::new(Mutex::new(Reply {
            status: 201,
            body: String::new(),
        }));
        let (port, mut rx) = listen(&Handle::current(), reply).unwrap();
        let original = Received {
            method: "PUT".into(),
            target: "/hook?x=1".into(),
            headers: vec![
                ("host".into(), "abc.lhr.life".into()),
                ("x-signature".into(), "sha256=f00".into()),
            ],
            body: br#"{"a":1}"#.to_vec(),
            truncated: false,
            at: chrono::Local::now(),
        };
        let base = format!("http://127.0.0.1:{port}/");
        assert_eq!(replay(&base, &original).await, Ok(201));
        let got = rx.recv().await.unwrap();
        assert_eq!(
            (got.method.as_str(), got.target.as_str()),
            ("PUT", "/hook?x=1")
        );
        assert_eq!(got.body, original.body);
        let header = |n: &str| {
            got.headers
                .iter()
                .find(|(k, _)| k == n)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(header("x-signature").as_deref(), Some("sha256=f00"));
        assert_eq!(header("host"), Some(format!("127.0.0.1:{port}")));
    }
}
