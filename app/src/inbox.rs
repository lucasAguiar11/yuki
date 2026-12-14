//! Webhook inbox state (`yuki_inbox` does the listening): the local port, what
//! arrived, the reply, the tunnel. Kept on `Yuki` apart from the panel, so
//! switching panels keeps receiving; dropping it stops the listener and kills
//! the tunnel. Actions on a received request: `inbox_actions.rs`.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use gpui_kit::component::input::{EditorState, InputEvent, InputState};
use gpui_kit::*;
use yuki_inbox::{Received, Reply, Tunnel};

use crate::workspace::Yuki;

/// Older requests drop off past this.
const KEEP: usize = 200;

pub enum Public {
    Off,
    Starting,
    Up(String),
    Failed(String),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Body,
    Headers,
}

pub struct Inbox {
    pub port: u16,
    /// Oldest first, each with its arrival number.
    pub items: VecDeque<(u64, Received)>,
    seen: u64,
    /// Arrival number picked in the list; `None` follows the newest.
    pub selected: Option<u64>,
    pub tab: Tab,
    pub public: Public,
    /// The tunnel `public` came from (its chip); `None` before the first start.
    pub via: Option<String>,
    pub(crate) tunnel: Option<Tunnel>,
    /// Gets the PATH, starts the tunnel, relays its events (`inbox_tunnel.rs`).
    pub(crate) tunnel_task: Option<Task<()>>,
    /// Read by the listener on every request.
    pub(crate) reply: Arc<Mutex<Reply>>,
    pub reply_status: Entity<InputState>,
    pub reply_body: Entity<InputState>,
    pub replay_to: Entity<InputState>,
    /// The shown request's body, read-only; holds `view_for`'s.
    pub body_view: Entity<EditorState>,
    view_for: Option<u64>,
    _subs: [Subscription; 2],
    _listen: Task<()>,
}

impl Inbox {
    pub fn local_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn shown(&self) -> Option<&(u64, Received)> {
        match self.selected {
            Some(n) => self.items.iter().find(|(i, _)| *i == n),
            None => self.items.back(),
        }
    }

    /// Where a saved request or a cURL points: the replay base, else here.
    pub fn base(&self, cx: &App) -> String {
        let to = self.replay_to.read(cx).value().trim().to_string();
        if to.is_empty() {
            self.local_url()
        } else {
            to
        }
    }
}

/// Body text for the viewer + highlighter language.
fn body_text(r: &Received) -> (String, &'static str) {
    let raw = String::from_utf8_lossy(&r.body);
    match serde_json::from_str::<serde_json::Value>(&raw) {
        Ok(v) => (serde_json::to_string_pretty(&v).unwrap_or_default(), "json"),
        Err(_) => (raw.into_owned(), "text"),
    }
}

impl Yuki {
    pub(crate) fn inbox_listen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::notify::ask();
        let reply = Arc::new(Mutex::new(Reply::default()));
        let (port, mut rx) = match yuki_inbox::listen(self.backend.rt.handle(), reply.clone()) {
            Ok(l) => l,
            Err(e) => {
                self.status = t!("inbox: %{e}", e = e).into_owned().into();
                cx.notify();
                return;
            }
        };
        let listen = cx.spawn_in(window, async move |this, cx| {
            while let Some(r) = rx.recv().await {
                if this
                    .update_in(cx, |y, w, cx| y.inbox_push(r, w, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let input = |placeholder: &str, window: &mut Window, cx: &mut Context<Self>| {
            let placeholder = placeholder.to_string();
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let reply_status = input("200", window, cx);
        let reply_body = input(&t!("body (empty)"), window, cx);
        let replay_to = input("http://localhost:3000", window, cx);
        let body_view = cx.new(|cx| EditorState::new(window, cx).language("json"));
        let sync = |this: &mut Self, ev: &InputEvent, cx: &mut Context<Self>| {
            if let (InputEvent::Change, Some(ib)) = (ev, this.inbox.as_ref()) {
                // A final answer only: 1xx isn't one, anything unparsable is 200.
                let status = ib
                    .reply_status
                    .read(cx)
                    .value()
                    .trim()
                    .parse()
                    .ok()
                    .filter(|s| (200..=599).contains(s))
                    .unwrap_or(200);
                let body = ib.reply_body.read(cx).value().to_string();
                *ib.reply.lock().unwrap_or_else(|e| e.into_inner()) = Reply { status, body };
            }
        };
        let _subs = [
            cx.subscribe(&reply_status, move |this, _, ev, cx| sync(this, ev, cx)),
            cx.subscribe(&reply_body, move |this, _, ev, cx| sync(this, ev, cx)),
        ];
        self.inbox = Some(Inbox {
            port,
            items: VecDeque::new(),
            seen: 0,
            selected: None,
            tab: Tab::Body,
            public: Public::Off,
            via: None,
            tunnel: None,
            tunnel_task: None,
            reply,
            reply_status,
            reply_body,
            replay_to,
            body_view,
            view_for: None,
            _subs,
            _listen: listen,
        });
        cx.notify();
    }

    fn inbox_push(&mut self, r: Received, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ib) = self.inbox.as_mut() else {
            return;
        };
        // Nobody's looking at this window: tell macOS.
        if !window.is_window_active() {
            let ws = self
                .ws
                .as_ref()
                .map(|w| w.name.as_str())
                .unwrap_or_default();
            let title = format!("{} · {ws}", t!("inbox"));
            crate::notify::post(&title, &format!("{} {}", r.method, r.target));
        }
        ib.seen += 1;
        ib.items.push_back((ib.seen, r));
        if ib.items.len() > KEEP {
            let gone = ib.items.pop_front().map(|(n, _)| n);
            if ib.selected.is_some() && ib.selected == gone {
                ib.selected = None;
            }
        }
        self.inbox_view(window, cx);
    }

    pub(crate) fn inbox_stop(&mut self, cx: &mut Context<Self>) {
        self.inbox = None;
        cx.notify();
    }

    pub(crate) fn inbox_select(&mut self, n: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ib) = self.inbox.as_mut() {
            ib.selected = Some(n);
            self.inbox_view(window, cx);
        }
    }

    pub(crate) fn inbox_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if let Some(ib) = self.inbox.as_mut() {
            ib.tab = tab;
            cx.notify();
        }
    }

    /// Load the shown request's body into the viewer, once per request.
    fn inbox_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ib) = self.inbox.as_mut() else {
            return;
        };
        let Some((n, (text, lang))) = ib.shown().map(|(n, r)| (*n, body_text(r))) else {
            return cx.notify();
        };
        if ib.view_for != Some(n) {
            ib.view_for = Some(n);
            ib.body_view.update(cx, |s, cx| {
                s.set_highlighter(lang, cx);
                s.set_value(text, window, cx);
            });
        }
        cx.notify();
    }
}
