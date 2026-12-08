//! Tools the host app answers: their state lives in its UI (port forwards, the
//! webhook inbox) or needs its logic (import's secret sealing, the git panel).
//! The engine only lists them and relays each call over a channel.

use serde_json::Value;
use tokio::sync::{mpsc, oneshot};

use super::ApiBackend;
use crate::protocol::{ToolDef, ToolResult};

pub struct AppCall {
    pub name: String,
    pub args: Value,
    pub reply: oneshot::Sender<ToolResult>,
}

pub struct AppTools {
    pub defs: Vec<ToolDef>,
    pub calls: mpsc::UnboundedSender<AppCall>,
}

impl ApiBackend {
    /// `None` when `name` isn't an app tool.
    pub(super) async fn call_app_tool(&self, name: &str, args: Value) -> Option<ToolResult> {
        let tools = self.app_tools.get()?;
        if !tools.defs.iter().any(|d| d.name == name) {
            return None;
        }
        let (reply, answer) = oneshot::channel();
        let call = AppCall {
            name: name.to_string(),
            args,
            reply,
        };
        let gone = || ToolResult::error("the Yuki app isn't answering");
        if tools.calls.send(call).is_err() {
            return Some(gone());
        }
        Some(answer.await.unwrap_or_else(|_| gone()))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::protocol::obj_schema;

    #[tokio::test]
    async fn app_tools_are_listed_and_relayed() {
        let dir = tempfile::tempdir().unwrap();
        let b = ApiBackend::open(dir.path().to_path_buf(), Arc::new(|_, _| {})).unwrap();
        let (calls, mut rx) = mpsc::unbounded_channel();
        let def = ToolDef {
            name: "inbox.list".into(),
            description: String::new(),
            input_schema: obj_schema(&[], &[]),
        };
        let _ = b.app_tools.set(AppTools {
            defs: vec![def],
            calls,
        });
        assert!(b.tools().iter().any(|t| t.name == "inbox.list"));
        tokio::spawn(async move {
            let call = rx.recv().await.unwrap();
            let _ = call
                .reply
                .send(ToolResult::text(call.args["x"].to_string()));
        });
        let r = b
            .call_tool("inbox.list", serde_json::json!({ "x": 1 }))
            .await;
        assert_eq!(r.content[0].text, "1");
        // The app stopped answering: an error, not a hang.
        let r = b.call_tool("inbox.list", Value::Null).await;
        assert_eq!(r.is_error, Some(true));
        let r = b.call_tool("nope.tool", Value::Null).await;
        assert!(r.content[0].text.contains("Unknown tool"));
    }
}
