//! MCP `forward.*`: the agent starts and stops the forwards the user saved.
//! It never creates one (a forward spawns `kubectl`/`ssh` from its fields),
//! and a prod one is left to the user.

use std::time::{Duration, Instant};

use gpui_kit::*;
use serde_json::{json, Value};
use yuki_mcp::{protocol::ToolResult, resolve};

use crate::{
    backend::data_dir,
    forward::{self, PortForward},
    forwards::{self, State},
    mcp_tools::Reply,
};

fn state(s: &State) -> String {
    match s {
        State::Starting => "starting".into(),
        State::Up => "up".into(),
        State::Retrying(m) => format!("retrying: {m}"),
        State::Failed(m) => format!("failed: {m}"),
        State::Busy(m) => format!("port in use: {m}"),
    }
}

/// The panel's list when loaded (it may hold edits not yet written), else the disk's.
async fn list(ws: String, cx: &mut AsyncApp) -> Vec<PortForward> {
    let loaded = cx.update(|cx| forwards::entity(cx).read(cx).list(&ws).map(<[_]>::to_vec));
    if let Some(list) = loaded {
        return list;
    }
    cx.background_spawn(async move {
        resolve::workspace_setting::<Vec<PortForward>>(&ws, &data_dir(), forward::SETTING)
            .unwrap_or_default()
    })
    .await
}

fn row(ws: &str, def: &PortForward, cx: &App) -> Value {
    let f = forwards::entity(cx);
    let run = f.read(cx).run_of(ws, def);
    json!({
        "name": def.name,
        "localPort": def.local_port,
        "localUrl": format!("127.0.0.1:{}", def.local_port),
        "remote": def.remote(),
        "context": def.context,
        "prod": def.prod(),
        "state": run.map_or("stopped".into(), |r| state(&r.state)),
    })
}

pub fn call(name: &str, args: Value, reply: Reply, cx: &mut App) {
    let ws = args["workspaceId"].as_str().unwrap_or_default().to_string();
    let port = args["localPort"]
        .as_u64()
        .and_then(|p| u16::try_from(p).ok());
    match name {
        "forward.list" => cx
            .spawn(async move |cx| {
                let list = list(ws.clone(), cx).await;
                let rows = cx.update(|cx| list.iter().map(|d| row(&ws, d, cx)).collect::<Vec<_>>());
                _ = reply.send(ToolResult::json(&rows));
            })
            .detach(),
        "forward.stop" => {
            let Some(port) = port else {
                _ = reply.send(ToolResult::error("missing required field: localPort"));
                return;
            };
            forwards::entity(cx).update(cx, |f, cx| f.stop(port, cx));
            _ = reply.send(ToolResult::text(format!("stopped 127.0.0.1:{port}")));
        }
        _ => cx
            .spawn(async move |cx| {
                _ = reply.send(start(ws, port, cx).await);
            })
            .detach(),
    }
}

/// Waits until the run is up or gave up (the supervisor's own timeout).
async fn start(ws: String, port: Option<u16>, cx: &mut AsyncApp) -> ToolResult {
    let Some(port) = port else {
        return ToolResult::error("missing required field: localPort");
    };
    let Some(def) = list(ws.clone(), cx)
        .await
        .into_iter()
        .find(|d| d.local_port == port)
    else {
        return ToolResult::error(format!(
            "no saved forward on local port {port} in this workspace; forward.list shows them"
        ));
    };
    if def.prod() {
        return ToolResult::error(
            "this forward points at a production context; the user starts it",
        );
    }
    if !def.complete() {
        return ToolResult::error(
            "this forward is missing fields; the user completes it in the app",
        );
    }
    cx.update(|cx| {
        forwards::entity(cx).update(cx, |f, cx| f.start(&ws, &def, cx));
    });
    let until = Instant::now() + Duration::from_secs(40);
    loop {
        let now = cx.update(|cx| {
            forwards::entity(cx)
                .read(cx)
                .run_of(&ws, &def)
                .map(|r| r.state.clone())
        });
        match now {
            Some(State::Starting) if Instant::now() < until => {}
            Some(State::Up) => {
                return ToolResult::text(format!("up: 127.0.0.1:{port} → {}", def.remote()))
            }
            Some(s) => return ToolResult::error(state(&s)),
            None => {
                return ToolResult::error(format!(
                    "127.0.0.1:{port} is taken by another forward; forward.stop it first"
                ))
            }
        }
        cx.background_executor()
            .timer(Duration::from_millis(250))
            .await;
    }
}
