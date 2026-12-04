//! The inbox tunnel: the app pref (never a workspace setting: a cloned workspace
//! can't run a command), its settings field, and starting it.

use gpui_kit::component::{h_flex, input::Input, v_flex, ActiveTheme as _, Sizable as _};
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use yuki_inbox::{TunnelEvent, DEFAULT_TUNNEL};

use crate::{
    curl::q,
    inbox::Public,
    prefs::Prefs,
    settings::SettingsScreen,
    settings_view::{choice, field},
    ui,
    workspace::Yuki,
};

#[derive(Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TunnelKind {
    /// `ssh` to localhost.run: nothing to install, rotating domain.
    #[default]
    LocalhostRun,
    /// Needs `ngrok` installed and logged in; a fixed domain if given.
    Ngrok,
    Command,
}

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelPrefs {
    #[serde(default)]
    pub kind: TunnelKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ngrok_domain: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
}

impl TunnelPrefs {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The shell line `yuki_inbox::start_tunnel` runs (`{port}` still in it).
    pub fn command_line(&self) -> String {
        match self.kind {
            TunnelKind::Ngrok => {
                // `--log stdout` (logfmt) is where the URL shows: without it
                // ngrok draws its own screen and prints nothing readable.
                let mut line = "ngrok http {port} --log stdout --log-format logfmt".to_string();
                let domain = self.ngrok_domain.trim();
                let domain = domain.strip_prefix("https://").unwrap_or(domain);
                let domain = domain.trim_end_matches('/');
                if !domain.is_empty() {
                    line += &format!(" --url={}", q(domain));
                }
                line
            }
            TunnelKind::Command if !self.command.trim().is_empty() => self.command.clone(),
            _ => DEFAULT_TUNNEL.into(),
        }
    }
}

impl TunnelKind {
    pub fn name(self) -> String {
        match self {
            Self::LocalhostRun => "localhost.run".into(),
            Self::Ngrok => "ngrok".into(),
            Self::Command => t!("command").into_owned(),
        }
    }
}

/// PATH as the user's shell has it (`resolve::system_env_snapshot`, once per
/// run). Blocking the first time.
pub fn shell_path() -> String {
    yuki_mcp::resolve::system_env_snapshot()
        .get("PATH")
        .cloned()
        .or_else(|| std::env::var("PATH").ok())
        .unwrap_or_default()
}

impl Yuki {
    /// Run the tunnel picked in settings → general. A running one is replaced
    /// (and killed). The user shell's PATH comes first, off the UI thread: the
    /// first read of it starts a shell.
    pub(crate) fn inbox_public(&mut self, cx: &mut Context<Self>) {
        let (command, via) = {
            let t = &cx.global::<Prefs>().tunnel;
            (t.command_line(), t.kind.name())
        };
        let rt = self.backend.rt.handle().clone();
        let Some(ib) = self.inbox.as_mut() else {
            return;
        };
        let port = ib.port;
        ib.tunnel = None;
        ib.via = Some(via);
        ib.public = Public::Starting;
        let path = cx.background_spawn(async { crate::inbox_tunnel::shell_path() });
        ib.tunnel_task = Some(cx.spawn(async move |this, cx| {
            let path = path.await;
            let mut rx = match yuki_inbox::start_tunnel(&rt, &command, port, &path) {
                Ok((tunnel, rx)) => {
                    let kept = this.update(cx, |y, _| {
                        if let Some(ib) = y.inbox.as_mut() {
                            ib.tunnel = Some(tunnel);
                        }
                    });
                    if kept.is_err() {
                        return;
                    }
                    rx
                }
                Err(e) => {
                    _ = this.update(cx, |y, cx| {
                        y.inbox_tunnel_event(TunnelEvent::Exited(e.to_string()), cx)
                    });
                    return;
                }
            };
            while let Some(ev) = rx.recv().await {
                if this
                    .update(cx, |y, cx| y.inbox_tunnel_event(ev, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn inbox_tunnel_event(&mut self, ev: TunnelEvent, cx: &mut Context<Self>) {
        if let Some(ib) = self.inbox.as_mut() {
            ib.public = match ev {
                TunnelEvent::Url(url) => Public::Up(url),
                TunnelEvent::Exited(msg) => Public::Failed(msg),
            };
            cx.notify();
        }
    }
}

/// `inbox tunnel  [localhost.run] [ngrok] [command]` and what the pick needs.
pub fn render(screen: &SettingsScreen, cx: &mut Context<SettingsScreen>) -> AnyElement {
    let tunnel = cx.global::<Prefs>().tunnel.clone();
    let kinds = [
        ("tunnel-lhr", TunnelKind::LocalhostRun),
        ("tunnel-ngrok", TunnelKind::Ngrok),
        ("tunnel-cmd", TunnelKind::Command),
    ]
    .map(|(id, kind)| {
        choice(id, kind.name(), tunnel.kind == kind, cx).on_click(cx.listener(
            move |this, _, _, cx| {
                cx.global_mut::<Prefs>().tunnel.kind = kind;
                this.save_prefs(cx.global::<Prefs>().clone(), cx);
                cx.notify();
            },
        ))
    });
    let g = &screen.general;
    let faint = ui::faint(cx);
    let note = |text: String| div().text_xs().text_color(faint).child(text);
    let detail = match tunnel.kind {
        TunnelKind::LocalhostRun => note(
            t!("nothing to install: the ssh macOS ships · no account · the address changes from time to time")
                .into_owned(),
        )
        .into_any_element(),
        TunnelKind::Ngrok => {
            let (color, status) = match g.ngrok {
                None => (faint, t!("looking for ngrok…")),
                Some(true) => (
                    cx.theme().green,
                    t!("✓ ngrok installed · log in once: ngrok config add-authtoken <token>"),
                ),
                Some(false) => (
                    cx.theme().red,
                    t!("ngrok not found · install it: brew install ngrok, then ngrok config add-authtoken <token> (token at dashboard.ngrok.com)"),
                ),
            };
            v_flex()
                .gap_1()
                .child(Input::new(&g.ngrok_domain).small())
                .child(note(
                    t!("fixed domain: your free one at dashboard.ngrok.com → Domains · empty gets a new address each time")
                        .into_owned(),
                ))
                .child(div().text_xs().text_color(color).child(status.into_owned()))
                .into_any_element()
        }
        TunnelKind::Command => v_flex()
            .gap_1()
            .child(Input::new(&g.tunnel).small())
            .child(note(
                t!("{port} is the local port · the first https:// address it prints with no path is the one shown · e.g. cloudflared tunnel --url http://127.0.0.1:{port}")
                    .into_owned(),
            ))
            .into_any_element(),
    };
    field(
        t!("inbox tunnel").into_owned(),
        v_flex()
            .gap_2()
            .child(h_flex().gap_2().children(kinds))
            .child(detail),
        None,
        cx,
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{TunnelKind, TunnelPrefs};

    fn ngrok(domain: &str) -> String {
        TunnelPrefs {
            kind: TunnelKind::Ngrok,
            ngrok_domain: domain.into(),
            ..Default::default()
        }
        .command_line()
    }

    #[test]
    fn ngrok_fixed_domain_as_typed_or_pasted() {
        let want = "ngrok http {port} --log stdout --log-format logfmt --url='me.ngrok-free.app'";
        assert_eq!(ngrok("me.ngrok-free.app"), want);
        assert_eq!(ngrok(" https://me.ngrok-free.app/ "), want);
        assert_eq!(
            ngrok(""),
            "ngrok http {port} --log stdout --log-format logfmt"
        );
    }

    #[test]
    fn empty_command_falls_back_to_localhost_run() {
        let t = TunnelPrefs {
            kind: TunnelKind::Command,
            ..Default::default()
        };
        assert_eq!(t.command_line(), yuki_inbox::DEFAULT_TUNNEL);
    }
}
