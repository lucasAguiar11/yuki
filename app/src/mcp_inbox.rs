//! MCP `inbox.*`: the webhook inbox of a window (the one already listening,
//! else the active one, else the first).

use std::time::{Duration, Instant};

use gpui_kit::*;
use serde_json::{json, Value};
use yuki_inbox::{Received, Reply as InboxReply};
use yuki_mcp::protocol::ToolResult;

use crate::{inbox::Public, mcp_tools::Reply, windows, workspace::Yuki};

fn pick(cx: &App) -> Option<(AnyWindowHandle, Entity<Yuki>)> {
    let all = windows::roots(cx);
    let listening = all.iter().position(|(_, y)| y.read(cx).inbox.is_some());
    all.into_iter().nth(listening.unwrap_or(0))
}

fn urls(y: &Yuki) -> Value {
    let Some(ib) = &y.inbox else {
        return json!({ "listening": false });
    };
    let public = match &ib.public {
        Public::Up(url) => json!(url),
        _ => Value::Null,
    };
    json!({ "listening": true, "localUrl": ib.local_url(), "publicUrl": public, "received": ib.items.len() })
}

fn summary(n: u64, r: &Received) -> Value {
    json!({ "n": n, "method": r.method, "target": r.target, "at": r.at.to_rfc3339(), "bytes": r.body.len(), "truncated": r.truncated })
}

pub fn call(name: &str, args: Value, reply: Reply, cx: &mut App) {
    let Some((handle, yuki)) = pick(cx) else {
        _ = reply.send(ToolResult::error("no Yuki window is open"));
        return;
    };
    let result = match name {
        "inbox.start" => {
            return start(
                args["public"].as_bool() == Some(true),
                handle,
                yuki,
                reply,
                cx,
            )
        }
        "inbox.stop" => {
            yuki.update(cx, |y, cx| y.inbox_stop(cx));
            ToolResult::text("inbox stopped")
        }
        "inbox.list" => {
            let after = args["after"].as_u64().unwrap_or(0);
            match &yuki.read(cx).inbox {
                None => ToolResult::error("the inbox isn't listening; inbox.start"),
                Some(ib) => ToolResult::json(
                    &ib.items
                        .iter()
                        .filter(|(n, _)| *n > after)
                        .map(|(n, r)| summary(*n, r))
                        .collect::<Vec<_>>(),
                ),
            }
        }
        "inbox.get" => match &yuki.read(cx).inbox {
            None => ToolResult::error("the inbox isn't listening; inbox.start"),
            Some(ib) => {
                let found = match args["n"].as_u64() {
                    Some(n) => ib.items.iter().find(|(i, _)| *i == n),
                    None => ib.items.back(),
                };
                match found {
                    None => ToolResult::error("no such request; inbox.list shows what arrived"),
                    Some((n, r)) => {
                        let mut v = summary(*n, r);
                        v["headers"] = json!(r.headers);
                        v["body"] = json!(String::from_utf8_lossy(&r.body));
                        ToolResult::json(&v)
                    }
                }
            }
        },
        _ => set_reply(&args, handle, &yuki, cx),
    };
    _ = reply.send(result);
}

/// The panel's fields show it too; the listener reads `ib.reply`.
fn set_reply(
    args: &Value,
    handle: AnyWindowHandle,
    yuki: &Entity<Yuki>,
    cx: &mut App,
) -> ToolResult {
    let status = args["status"].as_u64().map(|s| s as u16);
    if status.is_some_and(|s| !(200..=599).contains(&s)) {
        return ToolResult::error("status must be 200–599");
    }
    let body = args["body"].as_str().map(str::to_string);
    let done = handle.update(cx, |_, window, cx| {
        yuki.update(cx, |y, cx| {
            let ib = y.inbox.as_ref()?;
            let mut r = ib.reply.lock().unwrap_or_else(|e| e.into_inner());
            *r = InboxReply {
                status: status.unwrap_or(r.status),
                body: body.unwrap_or_else(|| r.body.clone()),
            };
            let (s, b) = (r.status.to_string(), r.body.clone());
            drop(r);
            ib.reply_status
                .update(cx, |i, cx| i.set_value(s, window, cx));
            ib.reply_body
                .update(cx, |i, cx| i.set_value(b.clone(), window, cx));
            Some(b)
        })
    });
    match done {
        Ok(Some(_)) => ToolResult::text("reply set"),
        _ => ToolResult::error("the inbox isn't listening; inbox.start"),
    }
}

fn start(public: bool, handle: AnyWindowHandle, yuki: Entity<Yuki>, reply: Reply, cx: &mut App) {
    let started = handle.update(cx, |_, window, cx| {
        yuki.update(cx, |y, cx| {
            if y.inbox.is_none() {
                y.inbox_listen(window, cx);
            }
            let ib = y.inbox.as_ref()?;
            if public && !matches!(ib.public, Public::Up(_) | Public::Starting) {
                y.inbox_public(cx);
            }
            Some(())
        })
    });
    if !matches!(started, Ok(Some(()))) {
        let status = yuki.read(cx).status.to_string();
        _ = reply.send(ToolResult::error(format!(
            "the inbox didn't start: {status}"
        )));
        return;
    }
    cx.spawn(async move |cx| {
        // The tunnel prints its URL after a few seconds.
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            let now = cx.update(|cx| {
                let y = yuki.read(cx);
                let waiting =
                    public && matches!(y.inbox.as_ref().map(|i| &i.public), Some(Public::Starting));
                let failed = match y.inbox.as_ref().map(|i| &i.public) {
                    Some(Public::Failed(m)) if public => Some(m.clone()),
                    _ => None,
                };
                (waiting, failed, urls(y))
            });
            let (waiting, failed, urls) = now;
            if let Some(m) = failed {
                _ = reply.send(ToolResult::error(format!(
                    "listening at {}, but the tunnel failed: {m}",
                    urls["localUrl"]
                )));
                return;
            }
            if !waiting || Instant::now() > until {
                _ = reply.send(ToolResult::json(&urls));
                return;
            }
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
        }
    })
    .detach();
}
