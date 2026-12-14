//! Requests pinned to the menu bar (sidebar → "pin to menu bar"): kept in
//! `settings.yaml` (this machine only), sent from the menu through
//! `send_http` like any send (history included), the last result shown
//! beside each.

use std::collections::HashMap;

use gpui_kit::*;
use serde::{Deserialize, Serialize};

use crate::{prefs::Prefs, session::Session, windows};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    pub workspace_id: String,
    pub request_id: String,
    /// `GET name` as it was when pinned.
    // ponytail: a rename shows once re-pinned; read the tree if that bites.
    pub label: String,
}

#[derive(Clone, PartialEq)]
pub enum Sent {
    Sending,
    Done { status: u16, ms: u64 },
    Failed(String),
}

/// The last send from the menu, by request id; memory only.
#[derive(Default)]
pub struct Results(pub HashMap<String, Sent>);

impl Global for Results {}

pub fn is_pinned(request_id: &str, cx: &App) -> bool {
    cx.global::<Prefs>()
        .pins
        .iter()
        .any(|p| p.request_id == request_id)
}

/// Pin `pin`, or unpin it when its request already is; saved in the background.
pub fn toggle(pin: Pin, cx: &mut App) {
    let prefs = cx.global_mut::<Prefs>();
    match prefs
        .pins
        .iter()
        .position(|p| p.request_id == pin.request_id)
    {
        Some(i) => _ = prefs.pins.remove(i),
        None => prefs.pins.push(pin),
    }
    let prefs = prefs.clone();
    cx.background_spawn(async move {
        if let Err(e) = prefs.save() {
            eprintln!("[prefs] {e}");
        }
    })
    .detach();
    crate::menubar::refresh(cx);
}

/// The environment the workspace's window has picked, else the one its
/// session remembers.
fn env_for(ws: &str, cx: &App) -> Option<String> {
    let shown = windows::roots(cx).into_iter().find_map(|(_, y)| {
        let y = y.read(cx);
        y.ws.as_ref()
            .is_some_and(|w| w.id == ws)
            .then(|| y.env_id(cx))
    });
    match shown {
        Some(env) => env,
        None => cx.global::<Session>().workspaces.get(ws)?.env.clone(),
    }
}

pub fn send(pin: Pin, cx: &mut App) {
    if cx.global::<Results>().0.get(&pin.request_id) == Some(&Sent::Sending) {
        return;
    }
    set(&pin.request_id, Sent::Sending, cx);
    let env = env_for(&pin.workspace_id, cx);
    let backend = windows::backend(cx);
    let api = backend.api.clone();
    let Pin {
        workspace_id,
        request_id,
        ..
    } = pin;
    let id = request_id.clone();
    let task = backend.rt.spawn(async move {
        api.send_http(workspace_id, request_id, env, None, None, false)
            .await
    });
    cx.spawn(async move |cx| {
        let sent =
            match (task.await.map_err(|e| e.to_string())).and_then(|r| r.map_err(|f| f.message)) {
                Ok(r) => Sent::Done {
                    status: r.status,
                    ms: r.timing.total_ms.round() as u64,
                },
                Err(e) => Sent::Failed(e),
            };
        cx.update(|cx| set(&id, sent, cx));
    })
    .detach();
}

fn set(id: &str, sent: Sent, cx: &mut App) {
    cx.global_mut::<Results>().0.insert(id.to_string(), sent);
    crate::menubar::refresh(cx);
}

impl crate::workspace::Yuki {
    pub(crate) fn toggle_pin(&mut self, id: &str, cx: &mut Context<Self>) {
        let (Some(ws), Some(req)) = (self.ws.as_ref(), self.request(id)) else {
            return;
        };
        let pin = Pin {
            workspace_id: ws.id.clone(),
            request_id: req.id.clone(),
            label: format!("{} {}", req.method, req.name),
        };
        // After this update: the menu reads every window, this one included.
        cx.defer(move |cx| toggle(pin, cx));
    }
}
