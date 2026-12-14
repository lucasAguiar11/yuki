//! What the menu bar item's menu lists (`lines`) and what a click does
//! (`pick`); `menubar.rs` turns the lines into an `NSMenu`. Sections: pinned
//! requests (`pins.rs`), every workspace's saved forwards, each window's
//! inbox, then open/quit.

use std::collections::HashMap;

use gpui_kit::*;

use crate::{
    forward::PortForward,
    forwards::{self, State},
    inbox::Public,
    pins::{self, Pin, Results, Sent},
    prefs::Prefs,
    windows,
};

#[derive(Clone, PartialEq)]
pub enum Pick {
    Send(Pin),
    Start(String, Box<PortForward>),
    Stop(u16),
    Listen(AnyWindowHandle),
    Unlisten(AnyWindowHandle),
    Copy(String),
    Open,
    Quit,
}

#[derive(Clone, PartialEq)]
pub enum Line {
    /// Grey, not clickable.
    Label(String),
    Item {
        title: String,
        on: bool,
        tip: String,
        pick: Pick,
    },
    Sep,
}

/// Workspace names by id, read once at launch (`menubar::init`).
#[derive(Default)]
pub struct Names(pub HashMap<String, String>);

impl Global for Names {}

/// A forward that won't come up (red) or keeps dropping (orange).
#[derive(Clone, Copy, PartialEq)]
pub enum Alert {
    Failing,
    Retrying,
}

pub fn alert(cx: &App) -> Option<Alert> {
    let runs = &forwards::entity(cx).read(cx).runs;
    let failing = |r: &&forwards::Run| matches!(r.state, State::Failed(_) | State::Busy(_));
    if runs.values().any(|r| failing(&r)) {
        return Some(Alert::Failing);
    }
    runs.values()
        .any(|r| matches!(r.state, State::Retrying(_)))
        .then_some(Alert::Retrying)
}

fn item(title: String, tip: impl Into<String>, pick: Pick) -> Line {
    Line::Item {
        title,
        on: false,
        tip: tip.into(),
        pick,
    }
}

fn section(out: &mut Vec<Line>, label: String) {
    if !out.is_empty() {
        out.push(Line::Sep);
    }
    out.push(Line::Label(label));
}

pub fn lines(cx: &App) -> Vec<Line> {
    let mut out = vec![];
    pinned(&mut out, cx);
    saved_forwards(&mut out, cx);
    inboxes(&mut out, cx);
    if !out.is_empty() {
        out.push(Line::Sep);
    }
    out.push(item(t!("open window").into_owned(), "", Pick::Open));
    out.push(item(t!("quit Yuki").into_owned(), "", Pick::Quit));
    out
}

fn pinned(out: &mut Vec<Line>, cx: &App) {
    let pins = &cx.global::<Prefs>().pins;
    if pins.is_empty() {
        return;
    }
    section(out, t!("requests").into_owned());
    for pin in pins {
        let (result, tip) = match cx.global::<Results>().0.get(&pin.request_id) {
            None => (String::new(), t!("click to send").into_owned()),
            Some(Sent::Sending) => (format!(" · {}", t!("sending…")), String::new()),
            Some(Sent::Done { status, ms }) => (
                format!(" · {status} · {ms} ms"),
                t!("click to send").into_owned(),
            ),
            Some(Sent::Failed(e)) => (format!(" · {}", t!("failed")), e.clone()),
        };
        out.push(item(
            format!("{}{result}", pin.label),
            tip,
            Pick::Send(pin.clone()),
        ));
    }
}

fn saved_forwards(out: &mut Vec<Line>, cx: &App) {
    let f = forwards::entity(cx).read(cx);
    let names = &cx.global::<Names>().0;
    let mut lists: Vec<_> = f.lists().filter(|(_, l)| !l.is_empty()).collect();
    lists.sort_by_key(|(ws, _)| names.get(*ws).cloned().unwrap_or_default());
    for (ws, list) in lists {
        let name = names.get(ws).map(String::as_str).unwrap_or(ws);
        section(out, format!("{} · {name}", t!("port forwards")));
        for def in list.iter().filter(|d| d.complete()) {
            let label = match def.name.is_empty() {
                true => def.remote(),
                false => def.name.clone(),
            };
            let port = def.local_port;
            let Some(run) = f.run_of(ws, def) else {
                let pick = Pick::Start(ws.clone(), Box::new(def.clone()));
                out.push(item(
                    format!("{label}  :{port}"),
                    t!("click to start"),
                    pick,
                ));
                continue;
            };
            let state = match &run.state {
                State::Up => String::new(),
                State::Starting => format!(" · {}", t!("connecting…")),
                State::Retrying(_) => format!(" · {}", t!("reconnecting…")),
                State::Failed(_) => format!(" · {}", t!("failed")),
                State::Busy(owner) => {
                    format!(" · {}", t!("port in use by %{owner}", owner = owner))
                }
            };
            out.push(Line::Item {
                title: format!("{label}  :{port}{state}"),
                on: run.state == State::Up,
                tip: t!("click to stop").into_owned(),
                pick: Pick::Stop(port),
            });
        }
    }
}

fn inboxes(out: &mut Vec<Line>, cx: &App) {
    let open = cx.windows();
    for (h, y) in windows::roots(cx) {
        if !open.contains(&h) {
            continue;
        }
        let y = y.read(cx);
        let ws = y.ws.as_ref().map(|w| w.name.as_str()).unwrap_or_default();
        section(out, format!("{} · {ws}", t!("inbox")));
        let Some(inbox) = &y.inbox else {
            out.push(item(
                t!("start listening").into_owned(),
                "",
                Pick::Listen(h),
            ));
            continue;
        };
        let url = match &inbox.public {
            Public::Up(url) => url.clone(),
            _ => inbox.local_url(),
        };
        out.push(item(
            url.clone(),
            t!("click to copy the url"),
            Pick::Copy(url),
        ));
        if let Some((_, r)) = inbox.items.back() {
            let at = r.at.format("%H:%M:%S");
            out.push(Line::Label(format!("{} {} · {at}", r.method, r.target)));
        }
        out.push(item(
            t!("stop listening").into_owned(),
            "",
            Pick::Unlisten(h),
        ));
    }
}

pub fn pick(line: Line, cx: &mut App) {
    let Line::Item { pick, .. } = line else {
        return;
    };
    let root = |h: AnyWindowHandle, cx: &App| {
        windows::roots(cx)
            .into_iter()
            .find_map(|(w, y)| (w == h).then_some(y))
    };
    match pick {
        Pick::Send(pin) => pins::send(pin, cx),
        Pick::Start(ws, def) => forwards::entity(cx).update(cx, |f, cx| f.start(&ws, &def, cx)),
        Pick::Stop(port) => forwards::entity(cx).update(cx, |f, cx| f.stop(port, cx)),
        Pick::Listen(h) => {
            if let Some(y) = root(h, cx) {
                _ = h.update(cx, |_, w, cx| y.update(cx, |y, cx| y.inbox_listen(w, cx)));
            }
        }
        Pick::Unlisten(h) => {
            if let Some(y) = root(h, cx) {
                y.update(cx, |y, cx| y.inbox_stop(cx));
            }
        }
        Pick::Copy(url) => cx.write_to_clipboard(ClipboardItem::new_string(url)),
        Pick::Open => {
            // `roots` can still hold a closed window's root.
            let open = cx.windows();
            match windows::roots(cx)
                .into_iter()
                .find(|(h, _)| open.contains(h))
            {
                Some((h, _)) => _ = h.update(cx, |_, w, _| w.activate_window()),
                None => windows::reopen(cx),
            }
            cx.activate(true);
        }
        Pick::Quit => windows::quit(cx),
    }
}
