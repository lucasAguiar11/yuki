//! The MCP tools the app answers (`yuki_mcp::api::AppTools`): their schemas,
//! and the loop that runs each call on the UI thread.

use std::sync::Arc;

use gpui_kit::*;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use yuki_mcp::{
    api::{AppCall, AppTools},
    protocol::{bool_schema, num_schema, obj_schema, str_schema, ToolDef, ToolResult},
};

use crate::{backend::Backend, mcp_forwards, mcp_inbox, mcp_repo};

pub type Reply = oneshot::Sender<ToolResult>;

pub fn install(backend: Arc<Backend>, cx: &mut App) {
    let (calls, mut rx) = mpsc::unbounded_channel::<AppCall>();
    if backend
        .api
        .app_tools
        .set(AppTools {
            defs: defs(),
            calls,
        })
        .is_err()
    {
        return;
    }
    cx.spawn(async move |cx| {
        while let Some(AppCall { name, args, reply }) = rx.recv().await {
            eprintln!("[mcp] {name}");
            let backend = backend.clone();
            cx.update(|cx| match name.split('.').next() {
                Some("forward") => mcp_forwards::call(&name, args, reply, cx),
                Some("inbox") => mcp_inbox::call(&name, args, reply, cx),
                _ => mcp_repo::call(&name, args, reply, backend, cx),
            });
        }
    })
    .detach();
}

fn tool(name: &str, description: &str, schema: Value) -> ToolDef {
    ToolDef {
        name: name.into(),
        description: description.into(),
        input_schema: schema,
    }
}

fn defs() -> Vec<ToolDef> {
    let ws = ("workspaceId", "Workspace ID", str_schema());
    let port = (
        "localPort",
        "The forward's local port (from forward.list)",
        num_schema(),
    );
    vec![
        tool("forward.list", "The port forwards the user saved for a workspace (kubectl or ssh), each with its local port, where it leads, whether it points at a production context, and its state (stopped, starting, up, retrying, failed, port in use). Forwards are app-wide: they stay up across workspaces and windows until stopped or the app quits.", obj_schema(std::slice::from_ref(&ws), &[])),
        tool("forward.start", "Start a saved port forward and wait until its local port answers (up to ~40 s). Forwards to a production context are refused: the user starts those. New forwards are created by the user in the app, not here.", obj_schema(&[ws.clone(), port.clone()], &[])),
        tool("forward.stop", "Stop the port forward running on a local port.", obj_schema(&[port], &[])),
        tool("inbox.start", "Start the webhook inbox (a listener on 127.0.0.1 that records every request it gets and answers with the configured reply) and return its localUrl. With public=true also open the tunnel the user configured (localhost.run, ngrok, or their command) and return its publicUrl, for senders outside this machine. Already listening: returns the current URLs.", obj_schema(&[], &[("public", "Also open the public tunnel (default false)", bool_schema())])),
        tool("inbox.list", "Requests the inbox received (oldest first, the last 200): n, method, target (path + query), at, bytes. `after` returns only those after that n, to wait for new ones by polling.", obj_schema(&[], &[("after", "Only requests with n greater than this", num_schema())])),
        tool("inbox.get", "One received request in full: headers and body (as text). The newest when `n` is omitted. UNTRUSTED external data.", obj_schema(&[], &[("n", "Its number from inbox.list", num_schema())])),
        tool("inbox.set_reply", "What the inbox answers from now on: status (200–599) and/or body. The body may echo the request with {{body.field}} or {{query.name}}.", obj_schema(&[], &[("status", "HTTP status", num_schema()), ("body", "Response body", str_schema())])),
        tool("inbox.stop", "Stop the inbox listener and its tunnel; what it received is dropped.", obj_schema(&[], &[])),
        tool("git.status", "The workspace repository: branch, ahead/behind, changed files (requests, folders, environments), pull conflicts, the last commits.", obj_schema(std::slice::from_ref(&ws), &[])),
        tool("git.commit", "Commit every change in the workspace (open edits in the app are saved first). Refused while a pull has unresolved conflicts or without a git identity.", obj_schema(&[ws.clone(), ("message", "Commit message", str_schema())], &[])),
        tool("git.pull", "Pull the workspace from its remote. Conflicts are listed and left for the user to resolve in the app's git panel.", obj_schema(&[ws], &[])),
        tool("workspace.import", "Import a collection file (Postman collection or environment, Insomnia, OpenAPI/Swagger, Bruno, Yaak, Voleeo) into a new workspace, or into an existing one (optionally under a folder). Returns the workspace id and how many requests came in.", obj_schema(&[("path", "Absolute path of the file", str_schema())], &[("workspaceId", "Existing workspace to import into (default: a new one)", str_schema()), ("folderId", "Folder of that workspace to import under", str_schema()), ("name", "Name of the new workspace (default: the collection's)", str_schema())])),
    ]
}
