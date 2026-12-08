//! MCP `git.*` and `workspace.import`. Git on a workspace a window shows goes
//! through that window's `git_op` (flushes open edits, refreshes the panel,
//! reopens tabs after a pull); otherwise it runs on its own.

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::*;
use serde_json::{json, Value};
use tokio::sync::oneshot;
use yuki_core::YukiError;
use yuki_mcp::protocol::ToolResult;

use crate::{
    backend::Backend,
    git::{load_view, GitOp},
    mcp_tools::Reply,
    transfer::Dest,
    transfer_ui::read_import,
    windows,
};

type Run = Box<dyn FnOnce(&Path) -> Result<Value, String> + Send>;

pub fn call(name: &str, args: Value, reply: Reply, backend: Arc<Backend>, cx: &mut App) {
    if name == "workspace.import" {
        return import(args, reply, backend, cx);
    }
    let Some(ws) = args["workspaceId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
    else {
        _ = reply.send(ToolResult::error("missing required field: workspaceId"));
        return;
    };
    if backend.api.workspaces.get(&ws).is_err() {
        _ = reply.send(ToolResult::error(format!("no workspace {ws}")));
        return;
    }
    let (run, busy, reload): (Run, &'static str, bool) = match name {
        "git.status" => {
            // Read-only: no edits to flush, no panel to block.
            let dir = backend.ws_dir(&ws);
            cx.background_spawn(async move { _ = reply.send(result(status(&dir))) })
                .detach();
            return;
        }
        "git.commit" => {
            let message = args["message"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_string();
            if message.is_empty() {
                _ = reply.send(ToolResult::error("missing required field: message"));
                return;
            }
            (
                Box::new(move |dir| commit(dir, &message)),
                "committing…",
                false,
            )
        }
        _ => (Box::new(pull), "pulling…", true),
    };
    git(ws, run, busy, reload, reply, backend, cx);
}

fn status(dir: &Path) -> Result<Value, String> {
    let v = load_view(dir).map_err(|e| e.to_string())?;
    Ok(json!({
        "isRepo": v.info.is_repo,
        "branch": v.info.branch,
        "hasRemote": v.info.has_remote,
        "ahead": v.info.ahead,
        "behind": v.info.behind,
        "merging": v.info.merging,
        "changes": v.changes,
        "conflicts": v.conflicts.iter().map(|c| &c.path).collect::<Vec<_>>(),
        "recent": v.log.iter().take(5).collect::<Vec<_>>(),
    }))
}

fn commit(dir: &Path, message: &str) -> Result<Value, String> {
    let info = yuki_git::repo_info(dir).map_err(|e| e.to_string())?;
    if !info.is_repo {
        return Err(
            "this workspace isn't a git repository; the user starts one in the git panel".into(),
        );
    }
    if info.merging {
        return Err("a pull left conflicts; the user resolves them in the app's git panel".into());
    }
    if !info.has_author {
        return Err("no git identity (name/email); the user sets it in the git panel".into());
    }
    if yuki_git::status(dir)
        .map_err(|e| e.to_string())?
        .files
        .is_empty()
    {
        return Err("nothing to commit".into());
    }
    let run = || -> Result<_, YukiError> {
        yuki_git::stage_all(dir)?;
        yuki_git::commit(dir, message, None)
    };
    let c = run().map_err(|e| e.to_string())?;
    Ok(json!({ "commit": c.short_id, "summary": c.summary }))
}

fn pull(dir: &Path) -> Result<Value, String> {
    let r = yuki_git::pull(dir, None).map_err(|e| e.to_string())?;
    let mut v = json!({ "upToDate": r.up_to_date, "fastForwarded": r.fast_forwarded, "conflicted": r.conflicted });
    if r.conflicted {
        let files = yuki_git::conflict_blobs(dir).map_err(|e| e.to_string())?;
        v["conflicts"] = json!(files.iter().map(|c| &c.path).collect::<Vec<_>>());
        v["next"] = json!("the user picks a side for each conflict in the app's git panel");
    }
    Ok(v)
}

fn git(
    ws: String,
    run: Run,
    busy: &'static str,
    reload: bool,
    reply: Reply,
    backend: Arc<Backend>,
    cx: &mut App,
) {
    let shown = windows::roots(cx)
        .into_iter()
        .find(|(_, y)| y.read(cx).ws.as_ref().is_some_and(|w| w.id == ws));
    let Some((handle, yuki)) = shown else {
        let dir = backend.ws_dir(&ws);
        cx.background_spawn(async move {
            _ = reply.send(result(run(&dir)));
        })
        .detach();
        return;
    };
    let (tx, rx) = oneshot::channel();
    let op: GitOp = Box::new(move |dir| {
        let out = run(dir);
        let shown = out
            .as_ref()
            .map(|_| None)
            .map_err(|e| YukiError::Git(e.clone()));
        _ = tx.send(out);
        shown
    });
    cx.spawn(async move |cx| {
        // One git action at a time: wait out the panel's, and reply once ours
        // has also reloaded the panel, so the next call finds it free.
        let idle = async |cx: &mut AsyncApp| {
            let until = Instant::now() + Duration::from_secs(30);
            while cx.update(|cx| yuki.read(cx).git.busy.is_some()) && Instant::now() < until {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
            }
        };
        idle(cx).await;
        cx.update(|cx| {
            _ = handle.update(cx, |_, window, cx| {
                yuki.update(cx, |y, cx| y.git_op(busy, reload, op, window, cx))
            });
        });
        // `git_op` drops the op without running it while another git action runs.
        let out = rx
            .await
            .unwrap_or_else(|_| Err("the git panel is busy; try again".into()));
        idle(cx).await;
        _ = reply.send(result(out));
    })
    .detach();
}

fn result(out: Result<Value, String>) -> ToolResult {
    match out {
        Ok(v) => ToolResult::json(&v),
        Err(e) => ToolResult::error(e),
    }
}

fn import(args: Value, reply: Reply, backend: Arc<Backend>, cx: &mut App) {
    let Some(path) = args["path"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
    else {
        _ = reply.send(ToolResult::error("missing required field: path"));
        return;
    };
    let existing = args["workspaceId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let folder = args["folderId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let name = args["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    cx.background_spawn(async move {
        let run = || -> Result<Value, String> {
            let (format, content, preview) = read_import(&path)?;
            let dest = match existing {
                Some(ws_id) => Dest::Existing { ws_id, folder },
                None => Dest::New(name.unwrap_or(preview.suggested_name)),
            };
            let done = backend
                .import(format, &content, None, &dest)
                .map_err(|e| e.to_string())?;
            let ws = &done.workspace.id;
            let event = match dest {
                Dest::New(_) => "mcp:workspaces:changed",
                Dest::Existing { .. } => "mcp:requests:changed",
            };
            (backend.api.notify)(event, json!({ "workspaceId": ws }));
            Ok(json!({
                "workspaceId": ws,
                "workspaceName": done.workspace.name,
                "requests": done.requests,
                "warnings": done.warnings,
            }))
        };
        _ = reply.send(result(run()));
    })
    .detach();
}
