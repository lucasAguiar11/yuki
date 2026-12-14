use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use yuki_core::YukiError;
use yuki_grpc::{DescriptorCache, GrpcExecutor, GrpcManager};
use yuki_http::HttpExecutor;
use yuki_storage::{
    CookieJarStore, EnvironmentStore, GrpcResponseStore, GrpcStore, GrpcTranscriptStore,
    RequestStore, ResponseStore, SelectionStore, SnapshotStore, WorkspaceStore, WsStore,
    WsTranscriptStore,
};
use yuki_ws::WsManager;

use crate::protocol::{ToolDef, ToolResult};

/// Return the string value of a required field, or an early-return error ToolResult.
/// Usage: `let val = require!(args, "fieldName");`
macro_rules! require {
    ($args:expr, $key:literal) => {
        match $args[$key].as_str() {
            Some(v) if !v.is_empty() => v.to_string(),
            _ => return ToolResult::error(concat!("missing required field: ", $key)),
        }
    };
}

// Child modules declared after the macro so they can use require! directly.
mod app_tools;
mod cookie;
mod env;
mod folder;
mod grpc;
mod redact;
mod request;
mod response;
mod snapshot;
mod sse;
mod tools;
mod websocket;
mod workspace;

pub use app_tools::{AppCall, AppTools};
pub use request::load::{LoadReport, LOAD_MAX_PARALLEL, LOAD_MAX_TOTAL};

/// Called after every mutating MCP tool call so the host can push events to
/// the frontend. Keeping this as a callback avoids a Tauri dependency in this crate.
pub type NotifyFn = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// Run a `ToolResult`-producing closure on the blocking pool so YAML/keychain
/// I/O never stalls the async runtime — mirrors `request_send`'s `spawn_blocking`
/// (CLAUDE.md rule #17). On a join panic we surface it as a tool error.
async fn run_blocking(f: impl FnOnce() -> ToolResult + Send + 'static) -> ToolResult {
    match tokio::task::spawn_blocking(f).await {
        Ok(r) => r,
        Err(e) => ToolResult::error(format!("Internal error: {e}")),
    }
}

/// Run mutating store / crypto work off the async runtime, returning its
/// `Result` so the caller can `notify` + serialize back on the runtime. Keeps
/// `std::fs` and keychain I/O off the runtime worker threads (CLAUDE.md
/// #17/#19) — the write-side counterpart to `run_blocking`.
async fn blocking<T, F>(f: F) -> Result<T, YukiError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, YukiError> + Send + 'static,
{
    match tokio::task::spawn_blocking(f).await {
        Ok(r) => r,
        Err(e) => Err(YukiError::Storage(format!("internal task error: {e}"))),
    }
}

pub struct ApiBackend {
    pub workspaces: WorkspaceStore,
    pub requests: RequestStore,
    pub environments: EnvironmentStore,
    pub cookies: CookieJarStore,
    pub responses: ResponseStore,
    pub snapshots: SnapshotStore,
    /// Machine-local active cookie jar selection — shared with the app so the
    /// agent sends with the same jar the user has selected (not synced via git).
    pub selections: SelectionStore,
    pub ws: WsStore,
    pub ws_transcripts: WsTranscriptStore,
    pub grpc: GrpcStore,
    pub grpc_responses: GrpcResponseStore,
    pub grpc_transcripts: GrpcTranscriptStore,
    pub executor: HttpExecutor,
    pub ws_manager: WsManager,
    pub grpc_executor: GrpcExecutor,
    pub grpc_manager: GrpcManager,
    pub grpc_descriptors: DescriptorCache,
    /// Emit a Tauri / IPC event to the frontend after a mutation.
    pub notify: NotifyFn,
    /// Used to load workspace encryption keys when resolving encrypted env vars
    /// and decrypting cookie jar values.
    pub app_data_dir: PathBuf,
    /// Set once by the host app (`AppTools`).
    pub app_tools: std::sync::OnceLock<AppTools>,
}

impl ApiBackend {
    /// Open every store under `app_data_dir`. `notify` fires after mutations.
    pub fn open(app_data_dir: PathBuf, notify: NotifyFn) -> Result<Self, YukiError> {
        let dir = &app_data_dir;
        let workspaces = WorkspaceStore::new(dir)?;
        Ok(Self {
            requests: RequestStore::new(dir)?,
            environments: EnvironmentStore::new(dir)?,
            cookies: CookieJarStore::new(dir)?,
            responses: ResponseStore::new(dir)?,
            snapshots: SnapshotStore::new(dir, workspaces.clone())?,
            selections: SelectionStore::new(dir)?,
            ws: WsStore::new(dir)?,
            ws_transcripts: WsTranscriptStore::new(dir)?,
            grpc: GrpcStore::new(dir)?,
            grpc_responses: GrpcResponseStore::new(dir)?,
            grpc_transcripts: GrpcTranscriptStore::new(dir)?,
            executor: HttpExecutor::new()?,
            ws_manager: WsManager::new(),
            grpc_executor: GrpcExecutor::new(),
            grpc_manager: GrpcManager::new(),
            grpc_descriptors: DescriptorCache::new(),
            workspaces,
            notify,
            app_data_dir,
            app_tools: Default::default(),
        })
    }

    pub fn tools(&self) -> Vec<ToolDef> {
        let app = self.app_tools.get().map(|t| t.defs.clone());
        tools::definitions()
            .into_iter()
            .chain(app.into_iter().flatten())
            .collect()
    }

    pub async fn call_tool(&self, name: &str, args: Value) -> ToolResult {
        match name {
            "workspace.list" => self.workspace_list(&args).await,
            "workspace.create" => self.workspace_create(&args).await,
            "workspace.set_auth" => self.workspace_set_auth(&args).await,
            "request.list" => self.request_list(&args).await,
            "request.get" => self.request_get(&args).await,
            "request.create" => self.request_create(&args).await,
            "request.update" => self.request_update(&args).await,
            "request.duplicate" => self.request_duplicate(&args).await,
            "request.delete" => self.request_delete(&args).await,
            "request.send" => self.request_send(&args).await,
            "request.load" => self.request_load(&args).await,
            "folder.create" => self.folder_create(&args).await,
            "folder.rename" => self.folder_rename(&args).await,
            "folder.set_auth" => self.folder_set_auth(&args).await,
            "folder.delete" => self.folder_delete(&args).await,
            "response.list" => self.response_list(&args).await,
            "response.get" => self.response_get(&args).await,
            "snapshot.save" => self.snapshot_save(&args).await,
            "snapshot.list" => self.snapshot_list(&args).await,
            "snapshot.get" => self.snapshot_get(&args).await,
            "snapshot.replay" => self.snapshot_replay(&args).await,
            "sse.tail" => self.sse_tail(&args).await,
            "sse.summary" => self.sse_summary(&args).await,
            "sse.assemble" => self.sse_assemble(&args).await,
            "env.list" => self.env_list(&args).await,
            "env.create" => self.env_create(&args).await,
            "env.set_variable" => self.env_set_variable(&args).await,
            "env.delete" => self.env_delete(&args).await,
            "cookie.list_jars" => self.cookie_list_jars(&args).await,
            "cookie.set_active_jar" => self.cookie_set_active_jar(&args).await,
            "cookie.set_cookie" => self.cookie_set_cookie(&args).await,
            "cookie.clear_jar" => self.cookie_clear_jar(&args).await,
            "websocket.list" => self.ws_list(&args).await,
            "websocket.create" => self.ws_create(&args).await,
            "websocket.connect" => self.ws_connect_tool(&args).await,
            "websocket.send" => self.ws_send(&args).await,
            "websocket.read_messages" => self.ws_read_messages(&args).await,
            "websocket.disconnect" => self.ws_disconnect(&args).await,
            "websocket.delete" => self.ws_delete(&args).await,
            "grpc.list" => self.grpc_list(&args).await,
            "grpc.create" => self.grpc_create(&args).await,
            "grpc.describe" => self.grpc_describe(&args).await,
            "grpc.call" => self.grpc_call_tool(&args).await,
            "grpc.stream_start" => self.grpc_stream_start_tool(&args).await,
            "grpc.stream_send" => self.grpc_stream_send_tool(&args).await,
            "grpc.stream_read" => self.grpc_stream_read(&args).await,
            "grpc.stream_close" => self.grpc_stream_close(&args).await,
            "grpc.delete" => self.grpc_delete(&args).await,
            _ => match self.call_app_tool(name, args).await {
                Some(r) => r,
                None => ToolResult::error(format!("Unknown tool: {name}")),
            },
        }
    }

    pub(crate) fn notify_requests(&self, workspace_id: &str) {
        (self.notify)(
            "mcp:requests:changed",
            serde_json::json!({ "workspaceId": workspace_id }),
        );
    }

    /// The workspace list or a workspace's own fields (auth) changed.
    pub(crate) fn notify_workspaces(&self, workspace_id: &str) {
        (self.notify)(
            "mcp:workspaces:changed",
            serde_json::json!({ "workspaceId": workspace_id }),
        );
    }

    pub(crate) fn notify_connections(&self, workspace_id: &str) {
        (self.notify)(
            "mcp:connections:changed",
            serde_json::json!({ "workspaceId": workspace_id }),
        );
    }

    pub(crate) fn notify_grpc(&self, workspace_id: &str) {
        (self.notify)(
            "mcp:grpc:changed",
            serde_json::json!({ "workspaceId": workspace_id }),
        );
    }

    pub(crate) fn notify_envs(&self, workspace_id: &str) {
        (self.notify)(
            "mcp:envs:changed",
            serde_json::json!({ "workspaceId": workspace_id }),
        );
    }

    pub(crate) fn notify_snapshots(&self, workspace_id: &str) {
        (self.notify)(
            "mcp:snapshots:changed",
            serde_json::json!({ "workspaceId": workspace_id }),
        );
    }

    pub(crate) fn notify_cookies(&self, workspace_id: &str) {
        (self.notify)(
            "mcp:cookies:changed",
            serde_json::json!({ "workspaceId": workspace_id }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::ApiBackend;
    use serde_json::Value;
    use std::sync::Arc;
    use yuki_grpc::{DescriptorCache, GrpcExecutor, GrpcManager};
    use yuki_http::HttpExecutor;
    use yuki_storage::{
        CookieJarStore, EnvironmentStore, GrpcResponseStore, GrpcStore, GrpcTranscriptStore,
        RequestStore, ResponseStore, SelectionStore, SnapshotStore, WorkspaceStore, WsStore,
        WsTranscriptStore,
    };
    use yuki_ws::WsManager;

    fn make_backend(dir: &tempfile::TempDir) -> ApiBackend {
        ApiBackend::open(dir.path().to_path_buf(), Arc::new(|_, _| {})).unwrap()
    }

    fn args(pairs: &[(&str, serde_json::Value)]) -> Value {
        let mut map = serde_json::Map::new();
        for (k, v) in pairs {
            map.insert(k.to_string(), v.clone());
        }
        Value::Object(map)
    }

    #[tokio::test]
    async fn missing_required_field_returns_error() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let result = b.call_tool("workspace.create", args(&[])).await;
        assert_eq!(result.is_error, Some(true));
        assert!(
            result.content[0].text.contains("name"),
            "error should mention the missing field"
        );
    }

    #[tokio::test]
    async fn empty_string_for_required_field_returns_error() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let result = b
            .call_tool(
                "workspace.create",
                args(&[("name", Value::String(String::new()))]),
            )
            .await;
        assert_eq!(result.is_error, Some(true));
    }

    #[tokio::test]
    async fn unknown_tool_returns_error() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let result = b.call_tool("nonexistent", args(&[])).await;
        assert_eq!(result.is_error, Some(true));
        assert!(result.content[0].text.contains("Unknown tool"));
    }

    #[tokio::test]
    async fn workspace_list_empty() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let result = b.call_tool("workspace.list", args(&[])).await;
        assert!(result.is_error.is_none());
        let v: Vec<Value> = serde_json::from_str(&result.content[0].text).unwrap();
        assert!(v.is_empty());
    }

    #[tokio::test]
    async fn workspace_create_and_list() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let created = b
            .call_tool(
                "workspace.create",
                args(&[("name", Value::String("My API".into()))]),
            )
            .await;
        assert!(created.is_error.is_none(), "create should succeed");
        let ws: Value = serde_json::from_str(&created.content[0].text).unwrap();
        assert_eq!(ws["name"], "My API");

        let listed = b.call_tool("workspace.list", args(&[])).await;
        let list: Vec<Value> = serde_json::from_str(&listed.content[0].text).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["name"], "My API");
    }

    #[tokio::test]
    async fn workspace_create_and_set_auth_notify() {
        // The app reloads its workspace list on this event; without it an
        // agent's new workspace only showed up after relaunching the app.
        use std::sync::Mutex;
        let dir = tempfile::tempdir().unwrap();
        let seen = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let sink = seen.clone();
        let b = ApiBackend::open(
            dir.path().to_path_buf(),
            Arc::new(move |event, payload| {
                let id = payload["workspaceId"].as_str().unwrap_or("").to_string();
                sink.lock().unwrap().push((event.to_string(), id));
            }),
        )
        .unwrap();
        let ws_id = ws(&b).await;
        b.call_tool(
            "workspace.set_auth",
            serde_json::json!({ "workspaceId": ws_id, "auth": { "kind": "bearer", "token": "t" } }),
        )
        .await;
        let changed: Vec<_> = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|(e, _)| e == "mcp:workspaces:changed")
            .map(|(_, id)| id.clone())
            .collect();
        assert_eq!(changed, [ws_id.clone(), ws_id]);
    }

    #[tokio::test]
    async fn sse_tools_read_stored_frames() {
        use yuki_core::{AuthConfig, HttpRequest, HttpResponse, HttpTiming, SseFrame};
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let (ws, req) = ("ws1", "req1");
        // seq 2 is a "ping"; the rest are "message" with a `delta` token.
        let frames: Vec<SseFrame> = (0..5)
            .map(|i| SseFrame {
                seq: i,
                event: Some(if i == 2 { "ping" } else { "message" }.into()),
                data: format!("{{\"delta\":\"t{i}\"}}"),
                last_event_id: None,
                retry: None,
                at_ms: i as f64 * 100.0,
            })
            .collect();
        let response = HttpResponse {
            request_id: req.into(),
            status: 200,
            status_text: "OK".into(),
            headers: vec![],
            body: String::new(),
            body_size: 30,
            body_is_text: true,
            body_windowed: false,
            body_line_count: 0,
            response_id: String::new(),
            timing: HttpTiming {
                dns_ms: 0.0,
                connect_ms: 0.0,
                tls_ms: 0.0,
                first_byte_ms: 0.0,
                download_ms: 0.0,
                total_ms: 400.0,
            },
            events: vec![],
            redirect_warning: None,
            captured_cookies: vec![],
            attached_cookies: vec![],
            sse_frames: frames,
            load_log: vec![],
        };
        let resolved_request = HttpRequest {
            id: req.into(),
            request_type: "http".into(),
            model: "request".into(),
            workspace_id: ws.into(),
            folder_id: None,
            method: "GET".into(),
            name: "Test".into(),
            url: "https://example.com/stream".into(),
            parameters: vec![],
            headers: vec![],
            body: None,
            auth: AuthConfig::None,
            order: 0.0,
            created_at: "2024-01-01T00:00:00.000000".into(),
            updated_at: "2024-01-01T00:00:00.000000".into(),
            variations: vec![],
            active_variation: None,
            settings: Default::default(),
        };
        b.responses
            .append(ws, req, response, resolved_request, None, 20)
            .unwrap();
        let base = || args(&[("workspaceId", ws.into()), ("requestId", req.into())]);

        let s = b.call_tool("sse.summary", base()).await;
        assert!(s.is_error.is_none(), "{}", s.content[0].text);
        let summary: Value = serde_json::from_str(&s.content[0].text).unwrap();
        assert_eq!(summary["stored"], 5);
        assert_eq!(summary["totalReceived"], 5); // last seq 4 + 1
        assert_eq!(summary["events"]["message"], 4);
        assert_eq!(summary["events"]["ping"], 1);

        let t = b
            .call_tool(
                "sse.tail",
                args(&[
                    ("workspaceId", ws.into()),
                    ("requestId", req.into()),
                    ("limit", 2.into()),
                ]),
            )
            .await;
        let tail: Value = serde_json::from_str(&t.content[0].text).unwrap();
        assert_eq!(tail["frames"].as_array().unwrap().len(), 2);
        assert_eq!(tail["frames"][1]["seq"], 4);

        // Assemble the `delta` field of message frames only → ping (seq 2) skipped.
        let a = b
            .call_tool(
                "sse.assemble",
                args(&[
                    ("workspaceId", ws.into()),
                    ("requestId", req.into()),
                    ("field", "delta".into()),
                    ("event", "message".into()),
                ]),
            )
            .await;
        let asm: Value = serde_json::from_str(&a.content[0].text).unwrap();
        assert_eq!(asm["assembled"], "t0t1t3t4");
        assert_eq!(asm["used"], 4);
    }

    #[tokio::test]
    async fn request_create_get_list() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws: Value = serde_json::from_str(
            &b.call_tool(
                "workspace.create",
                args(&[("name", Value::String("WS".into()))]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let ws_id = ws["id"].as_str().unwrap();

        let created = b
            .call_tool(
                "request.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("name", Value::String("Get Users".into())),
                    ("method", Value::String("GET".into())),
                    ("url", Value::String("https://api.example.com/users".into())),
                ]),
            )
            .await;
        assert!(
            created.is_error.is_none(),
            "create should succeed: {:?}",
            created.content[0].text
        );
        let req: Value = serde_json::from_str(&created.content[0].text).unwrap();
        let req_id = req["id"].as_str().unwrap();
        assert_eq!(req["method"], "GET");

        let got = b
            .call_tool(
                "request.get",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("requestId", Value::String(req_id.into())),
                ]),
            )
            .await;
        assert!(got.is_error.is_none());
        let got_req: Value = serde_json::from_str(&got.content[0].text).unwrap();
        assert_eq!(got_req["id"], req_id);

        let listed = b
            .call_tool(
                "request.list",
                args(&[("workspaceId", Value::String(ws_id.into()))]),
            )
            .await;
        let tree: Value = serde_json::from_str(&listed.content[0].text).unwrap();
        assert_eq!(tree["requests"].as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn request_get_missing_returns_error() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let result = b
            .call_tool(
                "request.get",
                args(&[
                    ("workspaceId", Value::String("ws1".into())),
                    ("requestId", Value::String("nonexistent".into())),
                ]),
            )
            .await;
        assert_eq!(result.is_error, Some(true));
    }

    #[tokio::test]
    async fn request_update_changes_method_and_url() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws: Value = serde_json::from_str(
            &b.call_tool(
                "workspace.create",
                args(&[("name", Value::String("WS".into()))]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let ws_id = ws["id"].as_str().unwrap();
        let req: Value = serde_json::from_str(
            &b.call_tool(
                "request.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("name", Value::String("R".into())),
                    ("method", Value::String("GET".into())),
                    ("url", Value::String("https://old.example.com".into())),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let req_id = req["id"].as_str().unwrap();

        let updated = b
            .call_tool(
                "request.update",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("requestId", Value::String(req_id.into())),
                    ("method", Value::String("POST".into())),
                    ("url", Value::String("https://new.example.com".into())),
                ]),
            )
            .await;
        assert!(updated.is_error.is_none());
        let u: Value = serde_json::from_str(&updated.content[0].text).unwrap();
        assert_eq!(u["method"], "POST");
        assert_eq!(u["url"], "https://new.example.com");
    }

    #[tokio::test]
    async fn request_update_sets_graphql_body() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let req: Value = serde_json::from_str(
            &b.call_tool(
                "request.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("name", Value::String("Gql".into())),
                    ("method", Value::String("GET".into())),
                    (
                        "url",
                        Value::String("https://api.example.com/graphql".into()),
                    ),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let req_id = req["id"].as_str().unwrap();

        let updated = b
            .call_tool(
                "request.update",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("requestId", Value::String(req_id.into())),
                    ("graphqlQuery", Value::String("query { me { id } }".into())),
                    ("graphqlVariables", Value::String(r#"{"x":1}"#.into())),
                ]),
            )
            .await;
        assert!(updated.is_error.is_none(), "{}", updated.content[0].text);
        let u: Value = serde_json::from_str(&updated.content[0].text).unwrap();
        // GraphQL body set, and the GET was auto-switched to POST.
        assert_eq!(u["method"], "POST");
        assert_eq!(u["body"]["kind"], "graphql");
        assert_eq!(u["body"]["text"], "query { me { id } }");
        assert_eq!(u["body"]["graphqlVariables"], r#"{"x":1}"#);
    }

    #[tokio::test]
    async fn request_notes_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let call = |tool: &'static str, a: Vec<(&'static str, Value)>| {
            let b = &b;
            async move {
                let r = b.call_tool(tool, args(&a)).await;
                assert!(r.is_error.is_none(), "{}", r.content[0].text);
                serde_json::from_str::<Value>(&r.content[0].text).unwrap()
            }
        };
        let created = call(
            "request.create",
            vec![
                ("workspaceId", Value::String(ws_id.clone())),
                ("name", Value::String("Login".into())),
                ("method", Value::String("POST".into())),
                ("url", Value::String("https://api.example.com/login".into())),
                ("notes", Value::String("# Login\nneeds `TOKEN`\n".into())),
            ],
        )
        .await;
        let id = created["id"].as_str().unwrap().to_string();
        let get = || {
            call(
                "request.get",
                vec![
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("requestId", Value::String(id.clone())),
                ],
            )
        };
        assert_eq!(get().await["notes"], "# Login\nneeds `TOKEN`\n");

        // An update without `notes` keeps them.
        call(
            "request.update",
            vec![
                ("workspaceId", Value::String(ws_id.clone())),
                ("requestId", Value::String(id.clone())),
                (
                    "url",
                    Value::String("https://api.example.com/v2/login".into()),
                ),
            ],
        )
        .await;
        assert_eq!(get().await["notes"], "# Login\nneeds `TOKEN`\n");

        let cleared = call(
            "request.update",
            vec![
                ("workspaceId", Value::String(ws_id.clone())),
                ("requestId", Value::String(id.clone())),
                ("notes", Value::String(String::new())),
            ],
        )
        .await;
        assert_eq!(cleared["notes"], "");
        assert!(!dir
            .path()
            .join(format!("workspaces/{ws_id}/req_{id}.md"))
            .exists());
    }

    #[tokio::test]
    async fn request_duplicate_creates_copy() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws: Value = serde_json::from_str(
            &b.call_tool(
                "workspace.create",
                args(&[("name", Value::String("WS".into()))]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let ws_id = ws["id"].as_str().unwrap();
        let req: Value = serde_json::from_str(
            &b.call_tool(
                "request.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("name", Value::String("Original".into())),
                    ("method", Value::String("GET".into())),
                    ("url", Value::String("https://example.com".into())),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let req_id = req["id"].as_str().unwrap();

        let dup = b
            .call_tool(
                "request.duplicate",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("requestId", Value::String(req_id.into())),
                ]),
            )
            .await;
        assert!(dup.is_error.is_none());
        let dup_req: Value = serde_json::from_str(&dup.content[0].text).unwrap();
        assert_ne!(dup_req["id"], req_id, "duplicate must have a new id");
        assert_eq!(dup_req["url"], "https://example.com");
    }

    #[tokio::test]
    async fn folder_create_and_rename() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws: Value = serde_json::from_str(
            &b.call_tool(
                "workspace.create",
                args(&[("name", Value::String("WS".into()))]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let ws_id = ws["id"].as_str().unwrap();

        let created = b
            .call_tool(
                "folder.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("name", Value::String("Auth".into())),
                ]),
            )
            .await;
        assert!(created.is_error.is_none());
        let folder: Value = serde_json::from_str(&created.content[0].text).unwrap();
        let folder_id = folder["id"].as_str().unwrap();
        assert_eq!(folder["name"], "Auth");

        let renamed = b
            .call_tool(
                "folder.rename",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("folderId", Value::String(folder_id.into())),
                    ("name", Value::String("Security".into())),
                ]),
            )
            .await;
        assert!(renamed.is_error.is_none());
    }

    #[tokio::test]
    async fn env_create_and_list() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws: Value = serde_json::from_str(
            &b.call_tool(
                "workspace.create",
                args(&[("name", Value::String("WS".into()))]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let ws_id = ws["id"].as_str().unwrap();

        let created = b
            .call_tool(
                "env.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("name", Value::String("Dev".into())),
                    ("color", Value::String("#ff0000".into())),
                ]),
            )
            .await;
        assert!(created.is_error.is_none());
        let env: Value = serde_json::from_str(&created.content[0].text).unwrap();
        let env_id = env["id"].as_str().unwrap();

        let listed = b
            .call_tool(
                "env.list",
                args(&[("workspaceId", Value::String(ws_id.into()))]),
            )
            .await;
        let envs: Vec<Value> = serde_json::from_str(&listed.content[0].text).unwrap();
        assert!(envs.iter().any(|e| e["id"] == env_id));
    }

    #[tokio::test]
    async fn env_set_variable_creates_then_updates() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws: Value = serde_json::from_str(
            &b.call_tool(
                "workspace.create",
                args(&[("name", Value::String("WS".into()))]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let ws_id = ws["id"].as_str().unwrap();
        let env: Value = serde_json::from_str(
            &b.call_tool(
                "env.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("name", Value::String("Dev".into())),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let env_id = env["id"].as_str().unwrap();

        let r = b
            .call_tool(
                "env.set_variable",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("envId", Value::String(env_id.into())),
                    ("key", Value::String("TOKEN".into())),
                    ("value", Value::String("abc".into())),
                ]),
            )
            .await;
        assert!(r.is_error.is_none());
        let updated: Value = serde_json::from_str(&r.content[0].text).unwrap();
        let vars = updated["variables"].as_array().unwrap();
        assert_eq!(vars.len(), 1);
        assert_eq!(vars[0]["key"], "TOKEN");
        // Values are masked by default, even in a write tool's echo-back.
        assert_eq!(vars[0]["value"], super::redact::MASK);

        let r2 = b
            .call_tool(
                "env.set_variable",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("envId", Value::String(env_id.into())),
                    ("key", Value::String("TOKEN".into())),
                    ("value", Value::String("xyz".into())),
                ]),
            )
            .await;
        assert!(r2.is_error.is_none());
        let updated2: Value = serde_json::from_str(&r2.content[0].text).unwrap();
        let vars2 = updated2["variables"].as_array().unwrap();
        assert_eq!(
            vars2.len(),
            1,
            "should update in place, not add a second entry"
        );

        // reveal=true exposes the real persisted value (via env.list).
        let envs: Value = serde_json::from_str(
            &b.call_tool(
                "env.list",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("reveal", Value::Bool(true)),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let env = envs
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == env_id)
            .unwrap();
        assert_eq!(env["variables"][0]["value"], "xyz");
    }

    #[tokio::test]
    async fn response_list_empty_for_new_request() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let result = b
            .call_tool(
                "response.list",
                args(&[
                    ("workspaceId", Value::String("ws1".into())),
                    ("requestId", Value::String("req1".into())),
                ]),
            )
            .await;
        assert!(result.is_error.is_none());
        let list: Vec<Value> = serde_json::from_str(&result.content[0].text).unwrap();
        assert!(list.is_empty());
    }

    #[tokio::test]
    async fn response_get_missing_returns_error() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let result = b
            .call_tool(
                "response.get",
                args(&[
                    ("workspaceId", Value::String("ws1".into())),
                    ("requestId", Value::String("req1".into())),
                    ("responseId", Value::String("nonexistent".into())),
                ]),
            )
            .await;
        assert_eq!(result.is_error, Some(true));
    }

    // ---------- cookie tools ----------

    /// Helper: create a workspace, return its id.
    async fn ws(b: &ApiBackend) -> String {
        let created = b
            .call_tool(
                "workspace.create",
                args(&[("name", Value::String("WS".into()))]),
            )
            .await;
        let v: Value = serde_json::from_str(&created.content[0].text).unwrap();
        v["id"].as_str().unwrap().to_string()
    }

    #[tokio::test]
    async fn cookie_list_jars_auto_creates_default() {
        // A fresh workspace has no jar files on disk; list should auto-create
        // the default jar so the AI never sees a workspace with zero jars.
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let result = b
            .call_tool(
                "cookie.list_jars",
                args(&[("workspaceId", Value::String(ws_id))]),
            )
            .await;
        assert!(result.is_error.is_none());
        let jars: Vec<Value> = serde_json::from_str(&result.content[0].text).unwrap();
        assert_eq!(jars.len(), 1);
        assert_eq!(jars[0]["id"], "default");
        assert_eq!(jars[0]["cookies"].as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn cookie_set_cookie_then_get_jar_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;

        let set = b
            .call_tool(
                "cookie.set_cookie",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("jarId", Value::String("default".into())),
                    ("domain", Value::String("api.example.com".into())),
                    ("name", Value::String("SESSION".into())),
                    ("value", Value::String("abc123".into())),
                ]),
            )
            .await;
        assert!(set.is_error.is_none(), "{}", set.content[0].text);
        let saved: Value = serde_json::from_str(&set.content[0].text).unwrap();
        assert_eq!(saved["name"], "SESSION");
        assert_eq!(saved["value"], "abc123");
        assert_eq!(saved["path"], "/");
        assert_eq!(saved["hostOnly"], true);

        let got = b
            .call_tool(
                "cookie.list_jars",
                args(&[
                    ("workspaceId", Value::String(ws_id)),
                    ("reveal", Value::Bool(true)),
                ]),
            )
            .await;
        let jars: Value = serde_json::from_str(&got.content[0].text).unwrap();
        let jar = jars
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["id"] == "default")
            .unwrap();
        let cookies = jar["cookies"].as_array().unwrap();
        assert_eq!(cookies.len(), 1);
        assert_eq!(cookies[0]["value"], "abc123");
    }

    #[tokio::test]
    async fn cookie_set_cookie_upserts_by_identity() {
        // (domain, path, name) is the RFC 6265 identity — re-setting the same
        // tuple must update in place, not append a duplicate.
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;

        for v in ["v1", "v2", "v3"] {
            let r = b
                .call_tool(
                    "cookie.set_cookie",
                    args(&[
                        ("workspaceId", Value::String(ws_id.clone())),
                        ("jarId", Value::String("default".into())),
                        ("domain", Value::String("example.com".into())),
                        ("name", Value::String("X".into())),
                        ("value", Value::String(v.into())),
                    ]),
                )
                .await;
            assert!(r.is_error.is_none());
        }
        let got = b
            .call_tool(
                "cookie.list_jars",
                args(&[
                    ("workspaceId", Value::String(ws_id)),
                    ("reveal", Value::Bool(true)),
                ]),
            )
            .await;
        let jars: Value = serde_json::from_str(&got.content[0].text).unwrap();
        let jar = jars
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["id"] == "default")
            .unwrap();
        let cookies = jar["cookies"].as_array().unwrap();
        assert_eq!(cookies.len(), 1, "upsert must collapse to a single entry");
        assert_eq!(cookies[0]["value"], "v3");
    }

    #[tokio::test]
    async fn cookie_clear_jar_empties_cookies() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        b.call_tool(
            "cookie.set_cookie",
            args(&[
                ("workspaceId", Value::String(ws_id.clone())),
                ("jarId", Value::String("default".into())),
                ("domain", Value::String("example.com".into())),
                ("name", Value::String("X".into())),
                ("value", Value::String("v".into())),
            ]),
        )
        .await;

        let cleared = b
            .call_tool(
                "cookie.clear_jar",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("jarId", Value::String("default".into())),
                ]),
            )
            .await;
        assert!(cleared.is_error.is_none());
        let jar: Value = serde_json::from_str(&cleared.content[0].text).unwrap();
        assert_eq!(jar["cookies"].as_array().unwrap().len(), 0);

        // Idempotence: clearing again on an empty jar still succeeds.
        let again = b
            .call_tool(
                "cookie.clear_jar",
                args(&[
                    ("workspaceId", Value::String(ws_id)),
                    ("jarId", Value::String("default".into())),
                ]),
            )
            .await;
        assert!(again.is_error.is_none());
    }

    #[tokio::test]
    async fn cookie_set_active_jar_updates_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        // Force the default jar to materialize.
        b.cookies.ensure_default(&ws_id).unwrap();
        let other = b.cookies.create(ws_id.clone(), "Other".into()).unwrap();

        let r = b
            .call_tool(
                "cookie.set_active_jar",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("jarId", Value::String(other.id.clone())),
                ]),
            )
            .await;
        assert!(r.is_error.is_none(), "{}", r.content[0].text);
        let res: Value = serde_json::from_str(&r.content[0].text).unwrap();
        assert_eq!(res["activeJarId"], other.id);
        // Persisted to the machine-local selection store (not workspace.yaml).
        assert_eq!(b.selections.active_jar(&ws_id), Some(other.id));
    }

    #[tokio::test]
    async fn cookie_set_active_jar_rejects_unknown_id() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let r = b
            .call_tool(
                "cookie.set_active_jar",
                args(&[
                    ("workspaceId", Value::String(ws_id)),
                    ("jarId", Value::String("jar_does_not_exist".into())),
                ]),
            )
            .await;
        assert_eq!(r.is_error, Some(true));
    }

    #[tokio::test]
    async fn cookie_set_cookie_rejects_invalid_same_site() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let r = b
            .call_tool(
                "cookie.set_cookie",
                args(&[
                    ("workspaceId", Value::String(ws_id)),
                    ("jarId", Value::String("default".into())),
                    ("domain", Value::String("example.com".into())),
                    ("name", Value::String("X".into())),
                    ("value", Value::String("v".into())),
                    ("sameSite", Value::String("bogus".into())),
                ]),
            )
            .await;
        assert_eq!(r.is_error, Some(true));
        assert!(r.content[0].text.contains("sameSite"));
    }

    // ---------- gRPC tools ----------

    #[tokio::test]
    async fn grpc_create_and_list() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let created = b
            .call_tool(
                "grpc.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("name", Value::String("Greeter".into())),
                    ("target", Value::String("localhost:50051".into())),
                ]),
            )
            .await;
        assert!(created.is_error.is_none(), "{}", created.content[0].text);
        let g: Value = serde_json::from_str(&created.content[0].text).unwrap();
        assert_eq!(g["model"], "grpc_request");

        let listed = b
            .call_tool("grpc.list", args(&[("workspaceId", Value::String(ws_id))]))
            .await;
        let list: Vec<Value> = serde_json::from_str(&listed.content[0].text).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["target"], "localhost:50051");
    }

    #[tokio::test]
    async fn grpc_describe_unreachable_target_errors_cleanly() {
        // No server on this port → reflection connect fails with a tool error
        // (not a panic). Verifies the descriptor path is wired end to end.
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let created = b
            .call_tool(
                "grpc.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("name", Value::String("G".into())),
                    ("target", Value::String("127.0.0.1:1".into())),
                ]),
            )
            .await;
        let g: Value = serde_json::from_str(&created.content[0].text).unwrap();
        let id = g["id"].as_str().unwrap();
        let described = b
            .call_tool(
                "grpc.describe",
                args(&[
                    ("workspaceId", Value::String(ws_id)),
                    ("id", Value::String(id.into())),
                ]),
            )
            .await;
        assert_eq!(described.is_error, Some(true));
    }

    #[tokio::test]
    async fn grpc_call_persists_selection_and_notifies() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let count_clone = count.clone();
        let b = ApiBackend {
            workspaces: WorkspaceStore::new(dir.path()).unwrap(),
            requests: RequestStore::new(dir.path()).unwrap(),
            environments: EnvironmentStore::new(dir.path()).unwrap(),
            cookies: CookieJarStore::new(dir.path()).unwrap(),
            responses: ResponseStore::new(dir.path()).unwrap(),
            snapshots: SnapshotStore::new(dir.path(), WorkspaceStore::new(dir.path()).unwrap())
                .unwrap(),
            selections: SelectionStore::new(dir.path()).unwrap(),
            ws: WsStore::new(dir.path()).unwrap(),
            ws_transcripts: WsTranscriptStore::new(dir.path()).unwrap(),
            grpc: GrpcStore::new(dir.path()).unwrap(),
            grpc_responses: GrpcResponseStore::new(dir.path()).unwrap(),
            grpc_transcripts: GrpcTranscriptStore::new(dir.path()).unwrap(),
            executor: HttpExecutor::new().unwrap(),
            ws_manager: WsManager::new(),
            grpc_executor: GrpcExecutor::new(),
            grpc_manager: GrpcManager::new(),
            grpc_descriptors: DescriptorCache::new(),
            notify: Arc::new(move |event, _payload| {
                if event == "mcp:grpc:changed" {
                    count_clone.fetch_add(1, Ordering::SeqCst);
                }
            }),
            app_data_dir: dir.path().to_path_buf(),
            app_tools: Default::default(),
        };
        let ws_id = ws(&b).await;
        let created = b
            .call_tool(
                "grpc.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("name", Value::String("Greeter".into())),
                    ("target", Value::String("127.0.0.1:1".into())),
                ]),
            )
            .await;
        let g: Value = serde_json::from_str(&created.content[0].text).unwrap();
        let id = g["id"].as_str().unwrap().to_string();
        let after_create = count.load(Ordering::SeqCst);

        let called = b
            .call_tool(
                "grpc.call",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("id", Value::String(id.clone())),
                    ("service", Value::String("helloworld.Greeter".into())),
                    ("method", Value::String("SayHello".into())),
                ]),
            )
            .await;
        assert_eq!(
            called.is_error,
            Some(true),
            "call without a server should fail at resolution"
        );

        let listed = b
            .call_tool("grpc.list", args(&[("workspaceId", Value::String(ws_id))]))
            .await;
        let list: Vec<Value> = serde_json::from_str(&listed.content[0].text).unwrap();
        let stored = list.iter().find(|x| x["id"] == id.as_str()).unwrap();
        assert_eq!(stored["service"], "helloworld.Greeter", "service persisted");
        assert_eq!(stored["method"], "SayHello", "method persisted");
        assert!(
            count.load(Ordering::SeqCst) > after_create,
            "grpc.call should emit mcp:grpc:changed"
        );
    }

    #[tokio::test]
    async fn request_update_sets_auth_and_notifies() {
        // The agent can set request auth via request.update; it persists and emits
        // `mcp:requests:changed` so the open AUTH tab refreshes. Regression: there
        // was no way to set auth through MCP at all.
        use std::sync::atomic::{AtomicUsize, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let count_clone = count.clone();
        let b = ApiBackend {
            workspaces: WorkspaceStore::new(dir.path()).unwrap(),
            requests: RequestStore::new(dir.path()).unwrap(),
            environments: EnvironmentStore::new(dir.path()).unwrap(),
            cookies: CookieJarStore::new(dir.path()).unwrap(),
            responses: ResponseStore::new(dir.path()).unwrap(),
            snapshots: SnapshotStore::new(dir.path(), WorkspaceStore::new(dir.path()).unwrap())
                .unwrap(),
            selections: SelectionStore::new(dir.path()).unwrap(),
            ws: WsStore::new(dir.path()).unwrap(),
            ws_transcripts: WsTranscriptStore::new(dir.path()).unwrap(),
            grpc: GrpcStore::new(dir.path()).unwrap(),
            grpc_responses: GrpcResponseStore::new(dir.path()).unwrap(),
            grpc_transcripts: GrpcTranscriptStore::new(dir.path()).unwrap(),
            executor: HttpExecutor::new().unwrap(),
            ws_manager: WsManager::new(),
            grpc_executor: GrpcExecutor::new(),
            grpc_manager: GrpcManager::new(),
            grpc_descriptors: DescriptorCache::new(),
            notify: Arc::new(move |event, _payload| {
                if event == "mcp:requests:changed" {
                    count_clone.fetch_add(1, Ordering::SeqCst);
                }
            }),
            app_data_dir: dir.path().to_path_buf(),
            app_tools: Default::default(),
        };
        let ws_id = ws(&b).await;
        let created: Value = serde_json::from_str(
            &b.call_tool(
                "request.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("name", Value::String("R".into())),
                    ("method", Value::String("GET".into())),
                    ("url", Value::String("https://example.com".into())),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let req_id = created["id"].as_str().unwrap().to_string();
        let before = count.load(Ordering::SeqCst);

        let updated = b
            .call_tool(
                "request.update",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("requestId", Value::String(req_id.clone())),
                    (
                        "auth",
                        serde_json::json!({ "kind": "bearer", "token": "s3cr3t" }),
                    ),
                ]),
            )
            .await;
        assert!(updated.is_error.is_none(), "{}", updated.content[0].text);
        assert!(
            count.load(Ordering::SeqCst) > before,
            "auth update should emit mcp:requests:changed"
        );

        let got: Value = serde_json::from_str(
            &b.call_tool(
                "request.get",
                args(&[
                    ("workspaceId", Value::String(ws_id)),
                    ("requestId", Value::String(req_id)),
                    ("reveal", Value::Bool(true)),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        assert_eq!(got["auth"]["kind"], "bearer");
        assert_eq!(got["auth"]["token"], "s3cr3t");
    }

    #[tokio::test]
    async fn variation_secrets_are_masked_and_unknown_variation_fails_send() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let call = |tool: &'static str, a: Vec<(&'static str, Value)>| {
            let b = &b;
            async move { b.call_tool(tool, args(&a)).await }
        };
        let created: Value = serde_json::from_str(
            &call(
                "request.create",
                vec![
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("name", Value::String("R".into())),
                    ("method", Value::String("GET".into())),
                    ("url", Value::String("https://example.com".into())),
                ],
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let req_id = created["id"].as_str().unwrap().to_string();
        let mut req = b.requests.get_request(&ws_id, &req_id).unwrap();
        req.variations = vec![yuki_core::Variation {
            id: "v1".into(),
            name: "admin".into(),
            auth: Some(
                serde_json::from_value(serde_json::json!({ "kind": "bearer", "token": "adm1n" }))
                    .unwrap(),
            ),
            ..Default::default()
        }];
        b.requests.put_request(&req).unwrap();
        let ids = || {
            vec![
                ("workspaceId", Value::String(ws_id.clone())),
                ("requestId", Value::String(req_id.clone())),
            ]
        };
        let token = |r: &crate::protocol::ToolResult| -> Value {
            let v: Value = serde_json::from_str(&r.content[0].text).unwrap();
            v["variations"][0]["auth"]["token"].clone()
        };

        assert_eq!(
            token(&call("request.get", ids()).await),
            super::redact::MASK
        );
        let list: Value =
            serde_json::from_str(&call("request.list", ids()).await.content[0].text).unwrap();
        assert_eq!(
            list["requests"][0]["variations"][0]["auth"]["token"],
            super::redact::MASK
        );
        let mut upd = ids();
        upd.push(("url", Value::String("https://other".into())));
        assert_eq!(
            token(&call("request.update", upd).await),
            super::redact::MASK
        );
        assert_eq!(
            token(&call("request.duplicate", ids()).await),
            super::redact::MASK
        );
        let mut rev = ids();
        rev.push(("reveal", Value::Bool(true)));
        assert_eq!(token(&call("request.get", rev).await), "adm1n");

        let mut send = ids();
        send.push(("variation", Value::String("nope".into())));
        let res = call("request.send", send).await;
        assert!(
            res.content[0].text.contains("variation nope"),
            "{}",
            res.content[0].text
        );
    }

    #[tokio::test]
    async fn request_get_masks_auth_and_survives_masked_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let created: Value = serde_json::from_str(
            &b.call_tool(
                "request.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("name", Value::String("R".into())),
                    ("method", Value::String("GET".into())),
                    ("url", Value::String("https://example.com".into())),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let req_id = created["id"].as_str().unwrap().to_string();
        b.call_tool(
            "request.update",
            args(&[
                ("workspaceId", Value::String(ws_id.clone())),
                ("requestId", Value::String(req_id.clone())),
                (
                    "auth",
                    serde_json::json!({ "kind": "bearer", "token": "s3cr3t" }),
                ),
            ]),
        )
        .await;

        // Default read masks the secret.
        let masked: Value = serde_json::from_str(
            &b.call_tool(
                "request.get",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("requestId", Value::String(req_id.clone())),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        assert_eq!(masked["auth"]["token"], super::redact::MASK);

        // Echoing the masked value back on update must NOT wipe the real secret.
        b.call_tool(
            "request.update",
            args(&[
                ("workspaceId", Value::String(ws_id.clone())),
                ("requestId", Value::String(req_id.clone())),
                (
                    "auth",
                    serde_json::json!({ "kind": "bearer", "token": super::redact::MASK }),
                ),
            ]),
        )
        .await;
        let revealed: Value = serde_json::from_str(
            &b.call_tool(
                "request.get",
                args(&[
                    ("workspaceId", Value::String(ws_id)),
                    ("requestId", Value::String(req_id)),
                    ("reveal", Value::Bool(true)),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        assert_eq!(
            revealed["auth"]["token"], "s3cr3t",
            "masked round-trip must preserve the stored secret"
        );
    }

    #[tokio::test]
    async fn cookie_change_notifies() {
        // Mutations emit `mcp:cookies:changed` so the frontend reloads.
        use std::sync::atomic::{AtomicUsize, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let count_clone = count.clone();
        let b = ApiBackend {
            workspaces: WorkspaceStore::new(dir.path()).unwrap(),
            requests: RequestStore::new(dir.path()).unwrap(),
            environments: EnvironmentStore::new(dir.path()).unwrap(),
            cookies: CookieJarStore::new(dir.path()).unwrap(),
            responses: ResponseStore::new(dir.path()).unwrap(),
            snapshots: SnapshotStore::new(dir.path(), WorkspaceStore::new(dir.path()).unwrap())
                .unwrap(),
            selections: SelectionStore::new(dir.path()).unwrap(),
            ws: WsStore::new(dir.path()).unwrap(),
            ws_transcripts: WsTranscriptStore::new(dir.path()).unwrap(),
            grpc: GrpcStore::new(dir.path()).unwrap(),
            grpc_responses: GrpcResponseStore::new(dir.path()).unwrap(),
            grpc_transcripts: GrpcTranscriptStore::new(dir.path()).unwrap(),
            executor: HttpExecutor::new().unwrap(),
            ws_manager: WsManager::new(),
            grpc_executor: GrpcExecutor::new(),
            grpc_manager: GrpcManager::new(),
            grpc_descriptors: DescriptorCache::new(),
            notify: Arc::new(move |event, _payload| {
                if event == "mcp:cookies:changed" {
                    count_clone.fetch_add(1, Ordering::SeqCst);
                }
            }),
            app_data_dir: dir.path().to_path_buf(),
            app_tools: Default::default(),
        };
        let ws_id = ws(&b).await;
        b.call_tool(
            "cookie.set_cookie",
            args(&[
                ("workspaceId", Value::String(ws_id.clone())),
                ("jarId", Value::String("default".into())),
                ("domain", Value::String("example.com".into())),
                ("name", Value::String("X".into())),
                ("value", Value::String("v".into())),
            ]),
        )
        .await;
        b.call_tool(
            "cookie.clear_jar",
            args(&[
                ("workspaceId", Value::String(ws_id)),
                ("jarId", Value::String("default".into())),
            ]),
        )
        .await;
        assert_eq!(
            count.load(Ordering::SeqCst),
            2,
            "set + clear each fire once"
        );
    }

    async fn create_req(b: &ApiBackend, ws_id: &str) -> String {
        let created: Value = serde_json::from_str(
            &b.call_tool(
                "request.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.into())),
                    ("name", Value::String("R".into())),
                    ("method", Value::String("GET".into())),
                    ("url", Value::String("https://example.com".into())),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        created["id"].as_str().unwrap().to_string()
    }

    #[tokio::test]
    async fn request_create_with_headers_query_and_body() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let created: Value = serde_json::from_str(
            &b.call_tool(
                "request.create",
                args(&[
                    ("workspaceId", Value::String(ws_id)),
                    ("name", Value::String("R".into())),
                    ("method", Value::String("POST".into())),
                    ("url", Value::String("https://example.com".into())),
                    (
                        "headers",
                        serde_json::json!({ "X-Test": "1", "Accept": "application/json" }),
                    ),
                    ("queryParams", serde_json::json!({ "q": "hello" })),
                    (
                        "body",
                        serde_json::json!({ "kind": "json", "text": "{\"a\":1}" }),
                    ),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let headers = created["headers"].as_array().unwrap();
        assert_eq!(headers.len(), 2);
        assert!(headers
            .iter()
            .any(|h| h["name"] == "X-Test" && h["value"] == "1"));
        assert_eq!(created["parameters"].as_array().unwrap().len(), 1);
        assert_eq!(created["body"]["kind"], "json");
        assert_eq!(created["body"]["text"], "{\"a\":1}");
    }

    #[tokio::test]
    async fn request_create_rejects_unknown_body_kind() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let r = b
            .call_tool(
                "request.create",
                args(&[
                    ("workspaceId", Value::String(ws_id)),
                    ("name", Value::String("R".into())),
                    ("method", Value::String("POST".into())),
                    ("url", Value::String("https://example.com".into())),
                    ("body", serde_json::json!({ "kind": "multipart" })),
                ]),
            )
            .await;
        assert_eq!(r.is_error, Some(true));
    }

    #[tokio::test]
    async fn request_delete_removes_request() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let req_id = create_req(&b, &ws_id).await;
        let del = b
            .call_tool(
                "request.delete",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("requestId", Value::String(req_id)),
                ]),
            )
            .await;
        assert!(del.is_error.is_none(), "{}", del.content[0].text);
        let list: Value = serde_json::from_str(
            &b.call_tool(
                "request.list",
                args(&[("workspaceId", Value::String(ws_id))]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        assert_eq!(list["requests"].as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn env_set_variable_delete_removes_var() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let env: Value = serde_json::from_str(
            &b.call_tool(
                "env.create",
                args(&[
                    ("workspaceId", Value::String(ws_id.clone())),
                    ("name", Value::String("Dev".into())),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        let env_id = env["id"].as_str().unwrap().to_string();
        b.call_tool(
            "env.set_variable",
            args(&[
                ("workspaceId", Value::String(ws_id.clone())),
                ("envId", Value::String(env_id.clone())),
                ("key", Value::String("TOKEN".into())),
                ("value", Value::String("abc".into())),
            ]),
        )
        .await;
        let after: Value = serde_json::from_str(
            &b.call_tool(
                "env.set_variable",
                args(&[
                    ("workspaceId", Value::String(ws_id)),
                    ("envId", Value::String(env_id)),
                    ("key", Value::String("TOKEN".into())),
                    ("delete", Value::Bool(true)),
                ]),
            )
            .await
            .content[0]
                .text,
        )
        .unwrap();
        assert_eq!(after["variables"].as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn env_delete_rejects_global() {
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws_id = ws(&b).await;
        let r = b
            .call_tool(
                "env.delete",
                args(&[
                    ("workspaceId", Value::String(ws_id)),
                    ("envId", Value::String("global".into())),
                ]),
            )
            .await;
        assert_eq!(r.is_error, Some(true));
    }

    /// Parallel sends of one request must not cancel each other (the executor
    /// aborts a second in-flight send with the same id); one answer is kept.
    #[tokio::test]
    async fn load_run_counts_every_parallel_send_and_keeps_one_answer() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    while s.read(&mut buf).await.unwrap_or(0) > 0 {
                        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                        let ok = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
                        if s.write_all(ok).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws = b.workspaces.create("WS".into(), false).unwrap();
        let url = format!("http://127.0.0.1:{port}/");
        let req = b
            .requests
            .create_request(ws.id.clone(), None, "R".into(), "GET".into(), url)
            .unwrap();
        let done = Arc::new(AtomicUsize::new(0));
        let report = b
            .load_http(
                ws.id.clone(),
                req.id.clone(),
                None,
                20,
                5,
                done.clone(),
                false,
            )
            .await
            .unwrap();
        assert_eq!(report.statuses, vec![(200, 20)], "{:?}", report.errors);
        assert_eq!(done.load(Ordering::Relaxed), 20);
        assert_eq!(b.responses.list(&ws.id, &req.id).unwrap().len(), 1);
        let sample = report.sample.unwrap();
        assert_eq!(sample.request_id, req.id);
        // Every send is in the kept answer's load log, with its request (`>`)
        // and response (`<` + body) — not in its own timeline.
        let sends = |log: &[yuki_core::LoadLogEntry]| {
            log.iter().filter(|e| e.text.starts_with('#')).count()
        };
        assert_eq!(sends(&sample.load_log), 20);
        assert!(!sample.events.iter().any(|e| e.text.starts_with('#')));
        let first = sample
            .load_log
            .iter()
            .find(|e| e.text.starts_with('#'))
            .unwrap();
        assert!(first
            .events
            .iter()
            .any(|e| e.kind == "send" && e.text.starts_with("GET /")));
        assert!(first
            .events
            .iter()
            .any(|e| e.kind == "recv" && e.text.contains("200")));
        assert_eq!(first.body.as_deref(), Some("ok"));
        let stored = b.responses.list(&ws.id, &req.id).unwrap();
        let full = b
            .responses
            .get(&ws.id, &req.id, &stored[0].id)
            .unwrap()
            .unwrap();
        assert_eq!(sends(&full.response.load_log), 20);
        assert_eq!(full.response.load_log[1].body, sample.load_log[1].body);
    }

    #[tokio::test]
    async fn send_user_agent_default_then_general_then_workspace() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        // Answers each request with the `user-agent:` line it received.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    while let Ok(n @ 1..) = s.read(&mut buf).await {
                        let head = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
                        let ua = head.lines().find(|l| l.starts_with("user-agent:"));
                        let ua = ua.unwrap_or("none").trim().to_string();
                        let res = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{ua}",
                            ua.len()
                        );
                        if s.write_all(res.as_bytes()).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let mut ws = b.workspaces.create("WS".into(), false).unwrap();
        let url = format!("http://127.0.0.1:{port}/");
        let req = b
            .requests
            .create_request(ws.id.clone(), None, "R".into(), "GET".into(), url)
            .unwrap();
        let send = || b.send_http(ws.id.clone(), req.id.clone(), None, None, None, false);
        assert_eq!(send().await.unwrap().body, "user-agent: yuki");
        let global = crate::resolve::GlobalSettings {
            user_agent: "Global/1".into(),
            ..Default::default()
        };
        crate::resolve::set_global_settings(&b.app_data_dir, &global).unwrap();
        assert_eq!(send().await.unwrap().body, "user-agent: global/1");
        ws.headers.push(yuki_core::RequestParameter {
            id: "ua".into(),
            name: "User-Agent".into(),
            value: "Mine/2".into(),
            enabled: true,
        });
        b.workspaces.save(&ws).unwrap();
        let send = || b.send_http(ws.id.clone(), req.id.clone(), None, None, None, false);
        assert_eq!(send().await.unwrap().body, "user-agent: mine/2");
    }

    #[tokio::test]
    async fn send_dns_adds_general_hosts_and_workspace_wins_per_host() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    while let Ok(1..) = s.read(&mut buf).await {
                        let ok = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
                        if s.write_all(ok).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });
        let host = |name: &str, address: &str| yuki_core::DnsOverride {
            id: name.into(),
            enabled: true,
            hostname: name.into(),
            address: address.into(),
        };
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let mut ws = b.workspaces.create("WS".into(), false).unwrap();
        // Only 127.0.0.1 answers: a send lands only through the right override.
        ws.dns_overrides = vec![host("api.test", "127.0.0.1")];
        b.workspaces.save(&ws).unwrap();
        let general = crate::resolve::GlobalSettings {
            dns_overrides: vec![
                host("api.test", "127.0.0.2"),
                host("other.test", "127.0.0.1"),
            ],
            ..Default::default()
        };
        crate::resolve::set_global_settings(&b.app_data_dir, &general).unwrap();
        for name in ["api.test", "other.test"] {
            let url = format!("http://{name}:{port}/");
            let req = b
                .requests
                .create_request(ws.id.clone(), None, name.into(), "GET".into(), url)
                .unwrap();
            let resp = b
                .send_http(ws.id.clone(), req.id, None, None, None, false)
                .await;
            assert_eq!(
                resp.map(|r| r.status).map_err(|f| f.message),
                Ok(200),
                "{name}"
            );
        }
    }

    #[tokio::test]
    async fn snapshot_tools_save_list_get_and_replay_guard() {
        use yuki_core::{AuthConfig, HttpRequest, HttpResponse, HttpTiming, RequestParameter};
        let dir = tempfile::tempdir().unwrap();
        let b = make_backend(&dir);
        let ws = b.workspaces.create("WS".into(), false).unwrap();
        let req = b
            .requests
            .create_request(
                ws.id.clone(),
                None,
                "R".into(),
                "GET".into(),
                "https://example.com/users".into(),
            )
            .unwrap();
        // Give the stored request Bearer auth so save's redaction has a target.
        b.requests
            .update_request(
                &ws.id,
                &req.id,
                "GET".into(),
                req.url.clone(),
                vec![],
                vec![],
                None,
                AuthConfig::Bearer {
                    token: "tok".into(),
                    token_encrypted: false,
                    enabled: true,
                },
            )
            .unwrap();

        // A stored response whose resolved request carries the literal header,
        // the way the send path captures it (static auth folded in, auth None).
        let resolved = HttpRequest {
            id: req.id.clone(),
            request_type: "api".into(),
            model: "http_request".into(),
            workspace_id: ws.id.clone(),
            folder_id: None,
            method: "GET".into(),
            name: "R".into(),
            url: "https://example.com/users".into(),
            parameters: vec![],
            headers: vec![RequestParameter {
                id: "h1".into(),
                name: "Authorization".into(),
                value: "Bearer tok".into(),
                enabled: true,
            }],
            body: None,
            auth: AuthConfig::None,
            order: 0.0,
            created_at: "2024-01-01T00:00:00.000000".into(),
            updated_at: "2024-01-01T00:00:00.000000".into(),
            variations: vec![],
            active_variation: None,
            settings: Default::default(),
        };
        let response = HttpResponse {
            request_id: req.id.clone(),
            status: 200,
            status_text: "OK".into(),
            headers: vec![],
            body: "{\"ok\":true}".into(),
            body_size: 11,
            body_is_text: true,
            body_windowed: false,
            body_line_count: 1,
            response_id: String::new(),
            timing: HttpTiming {
                dns_ms: 0.0,
                connect_ms: 0.0,
                tls_ms: 0.0,
                first_byte_ms: 1.0,
                download_ms: 1.0,
                total_ms: 2.0,
            },
            events: vec![],
            redirect_warning: None,
            captured_cookies: vec![],
            attached_cookies: vec![],
            sse_frames: vec![],
            load_log: vec![],
        };
        let stored = b
            .responses
            .append(&ws.id, &req.id, response, resolved, None, 20)
            .unwrap();

        let saved = b
            .call_tool(
                "snapshot.save",
                args(&[
                    ("workspaceId", Value::String(ws.id.clone())),
                    ("requestId", Value::String(req.id.clone())),
                    ("responseId", Value::String(stored.id.clone())),
                ]),
            )
            .await;
        assert!(saved.is_error.is_none(), "{}", saved.content[0].text);
        let summary: Value = serde_json::from_str(&saved.content[0].text).unwrap();
        assert_eq!(summary["status"], 200);
        let snapshot_id = summary["id"].as_str().unwrap().to_string();

        // list → one lightweight summary, no body payload
        let listed = b
            .call_tool(
                "snapshot.list",
                args(&[
                    ("workspaceId", Value::String(ws.id.clone())),
                    ("requestId", Value::String(req.id.clone())),
                ]),
            )
            .await;
        let list: Vec<Value> = serde_json::from_str(&listed.content[0].text).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].get("response").is_none());

        // get → body readable, auth-derived header redacted at save time
        let got = b
            .call_tool(
                "snapshot.get",
                args(&[
                    ("workspaceId", Value::String(ws.id.clone())),
                    ("snapshotId", Value::String(snapshot_id.clone())),
                ]),
            )
            .await;
        let snap: Value = serde_json::from_str(&got.content[0].text).unwrap();
        assert_eq!(snap["response"]["body"], "{\"ok\":true}");
        let header_value = snap["request"]["headers"][0]["value"].as_str().unwrap();
        assert!(
            !header_value.contains("tok"),
            "secret leaked: {header_value}"
        );

        // replay → refused: unencrypted workspace redacted the auth, nothing to replay with
        let replayed = b
            .call_tool(
                "snapshot.replay",
                args(&[
                    ("workspaceId", Value::String(ws.id.clone())),
                    ("snapshotId", Value::String(snapshot_id)),
                ]),
            )
            .await;
        assert_eq!(replayed.is_error, Some(true));
        assert!(replayed.content[0].text.contains("encryption"));
    }
}
