//! What a received webhook can become: a cURL, a saved request (through the
//! cURL importer, so both map headers and body the same way), or a replay to
//! the `replay to` base.

use gpui_kit::*;
use yuki_inbox::{kept_header, Received};

use crate::{curl::q, items::Op, paste_curl, workspace::Yuki};

pub fn as_curl(r: &Received, base: &str) -> String {
    let url = format!("{}{}", base.trim().trim_end_matches('/'), r.target);
    // The method comes from whoever called the URL: quoted like the rest, so
    // pasting the cURL into a shell runs nothing it carries.
    let mut args = vec![format!("curl -X {} {}", q(&r.method), q(&url))];
    for (k, v) in r.headers.iter().filter(|(k, _)| kept_header(k)) {
        args.push(format!("-H {}", q(&format!("{k}: {v}"))));
    }
    if !r.body.is_empty() {
        args.push(format!(
            "--data-raw {}",
            q(&String::from_utf8_lossy(&r.body))
        ));
    }
    args.join(" \\\n  ")
}

impl Yuki {
    fn inbox_shown(&self, cx: &App) -> Option<(Received, String)> {
        let ib = self.inbox.as_ref()?;
        Some((ib.shown()?.1.clone(), ib.base(cx)))
    }

    pub(crate) fn inbox_copy_curl(&mut self, cx: &mut Context<Self>) {
        let Some((r, base)) = self.inbox_shown(cx) else {
            return;
        };
        let text = as_curl(&r, &base);
        crate::clip_curl::mark_seen(&text, cx);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status = t!("copied as cURL").into_owned().into();
        cx.notify();
    }

    /// A new request in the workspace (inside the sidebar focus), opened.
    pub(crate) fn inbox_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((r, base)) = self.inbox_shown(cx) else {
            return;
        };
        let curl = as_curl(&r, &base);
        let name = format!("{} {}", r.method, r.target.split('?').next().unwrap_or("/"));
        let parent = self.within_focus(None);
        let op: Op = Box::new(move |s, ws| {
            let mut req = s.create_request(ws.into(), parent, name, "GET".into(), String::new())?;
            paste_curl::apply(&curl, &mut req);
            s.put_request(&req)?;
            Ok(Some(req.id))
        });
        self.mutate(false, op, window, cx);
    }

    pub(crate) fn inbox_replay(&mut self, cx: &mut Context<Self>) {
        let Some((r, to)) = self.inbox_shown(cx) else {
            return;
        };
        let url = format!("{}{}", to.trim_end_matches('/'), r.target);
        let task = self
            .backend
            .rt
            .spawn(async move { yuki_inbox::replay(&to, &r).await });
        self.status = t!("replaying to %{url}…", url = url).into_owned().into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let msg = match task.await {
                Ok(Ok(status)) => t!("%{url} answered %{status}", url = url, status = status),
                Ok(Err(e)) => t!("replay failed: %{e}", e = e),
                Err(e) => t!("replay failed: %{e}", e = e),
            };
            _ = this.update(cx, |y, cx| {
                y.status = msg.into_owned().into();
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::as_curl;
    use yuki_core::{BodyKind, HttpRequest};
    use yuki_inbox::Received;

    #[test]
    fn saved_request_keeps_method_path_headers_and_body() {
        let r = Received {
            method: "POST".into(),
            target: "/hook?x=1".into(),
            headers: vec![
                ("host".into(), "abc.lhr.life".into()),
                ("x-forwarded-for".into(), "1.2.3.4".into()),
                ("content-type".into(), "application/json".into()),
                ("x-signature".into(), "it's=1".into()),
            ],
            body: br#"{"msg":"it's paid"}"#.to_vec(),
            truncated: false,
            at: chrono::Local::now(),
        };
        let mut req: HttpRequest = serde_json::from_value(serde_json::json!({
            "id": "r", "type": "http_request", "model": "http_request", "workspaceId": "w",
            "folderId": null, "method": "GET", "name": "r", "url": "",
            "createdAt": "", "updatedAt": ""
        }))
        .unwrap();
        assert!(crate::paste_curl::apply(
            &as_curl(&r, "http://localhost:3000/"),
            &mut req
        ));
        assert_eq!(req.method, "POST");
        assert_eq!(req.url, "http://localhost:3000/hook");
        assert_eq!(req.parameters[0].name, "x");
        let names: Vec<_> = req.headers.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["content-type", "x-signature"]);
        assert_eq!(req.headers[1].value, "it's=1");
        let body = req.body.unwrap();
        assert_eq!(body.kind, BodyKind::Json);
        assert_eq!(body.text, r#"{"msg":"it's paid"}"#);
    }
}
