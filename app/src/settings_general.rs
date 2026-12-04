//! Settings → general's send fields: one value for every workspace
//! (`resolve::GlobalSettings`, machine-local). They ride the screen's
//! autosave with the workspace fields; each workspace's own still wins or adds.

use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
use yuki_mcp::resolve::GlobalSettings;

use crate::{
    draft,
    prefs::Prefs,
    settings::{parse_names, SettingsScreen, AUTOSAVE_DELAY},
};

pub struct General {
    /// As last written.
    pub saved: GlobalSettings,
    pub skip_certs: bool,
    pub user_agent: Entity<InputState>,
    pub dns: Entity<TextareaState>,
    pub env: Entity<InputState>,
    pub proxy: Entity<InputState>,
    /// The inbox tunnel's text fields (`inbox_tunnel.rs`), app prefs.
    pub tunnel: Entity<InputState>,
    pub ngrok_domain: Entity<InputState>,
    /// `ngrok` on the login shell's PATH; `None` while looking.
    pub ngrok: Option<bool>,
    tunnel_save: Option<Task<()>>,
    _subs: [Subscription; 6],
}

impl General {
    pub fn new(
        saved: GlobalSettings,
        window: &mut Window,
        cx: &mut Context<SettingsScreen>,
    ) -> Self {
        let user_agent = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(yuki_core::DEFAULT_USER_AGENT)
                .default_value(saved.user_agent.clone())
        });
        let dns = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(4, 12)
                .default_value(draft::hosts_text(&saved.dns_overrides))
        });
        let env = cx.new(|cx| {
            InputState::new(window, cx).default_value(saved.system_env_allowlist.join(", "))
        });
        let proxy = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("http://proxy.corp:3128")
                .default_value(saved.proxy.clone())
        });
        let on_change =
            |this: &mut SettingsScreen, ev: &InputEvent, cx: &mut Context<SettingsScreen>| {
                if matches!(ev, InputEvent::Change) {
                    this.changed(cx);
                }
            };
        let tunnel_prefs = cx.global::<Prefs>().tunnel.clone();
        let tunnel = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(yuki_inbox::DEFAULT_TUNNEL)
                .default_value(tunnel_prefs.command.clone())
        });
        let ngrok_domain = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("your-name.ngrok-free.app")
                .default_value(tunnel_prefs.ngrok_domain)
        });
        // Pref edits apply at once (the next ▸ public url reads them) and are
        // written 400 ms after the last keystroke.
        let edit = |set: fn(&mut Prefs, String)| {
            move |this: &mut SettingsScreen,
                  input: Entity<InputState>,
                  ev: &InputEvent,
                  cx: &mut Context<SettingsScreen>| {
                if matches!(ev, InputEvent::Change) {
                    let value = input.read(cx).value().trim().to_string();
                    set(cx.global_mut::<Prefs>(), value);
                    this.general.tunnel_save = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(AUTOSAVE_DELAY).await;
                        _ = this.update(cx, |s, cx| s.save_prefs(cx.global::<Prefs>().clone(), cx));
                    }));
                }
            }
        };
        let _subs = [
            cx.subscribe(&user_agent, move |this, _, ev, cx| on_change(this, ev, cx)),
            cx.subscribe(&dns, move |this, _, ev, cx| on_change(this, ev, cx)),
            cx.subscribe(&env, move |this, _, ev, cx| on_change(this, ev, cx)),
            cx.subscribe(&proxy, move |this, _, ev, cx| on_change(this, ev, cx)),
            cx.subscribe(&tunnel, edit(|p, v| p.tunnel.command = v)),
            cx.subscribe(&ngrok_domain, edit(|p, v| p.tunnel.ngrok_domain = v)),
        ];
        let check = cx.background_spawn(async {
            yuki_inbox::installed("ngrok", &crate::inbox_tunnel::shell_path())
        });
        cx.spawn(async move |this, cx| {
            let found = check.await;
            _ = this.update(cx, |s, cx| {
                s.general.ngrok = Some(found);
                cx.notify();
            });
        })
        .detach();
        Self {
            skip_certs: saved.skip_certificate_check,
            saved,
            user_agent,
            dns,
            env,
            proxy,
            tunnel,
            ngrok_domain,
            ngrok: None,
            tunnel_save: None,
            _subs,
        }
    }

    /// Quit: a tunnel edit still waiting on its save.
    pub fn flush_blocking(&self, cx: &App) {
        if self.tunnel_save.is_some() {
            if let Err(e) = cx.global::<Prefs>().save() {
                eprintln!("[yuki] failed to save settings: {e}");
            }
        }
    }

    /// Closing the screen: a tunnel edit still on its timer is due now, else
    /// dropping the screen cancels the timer and the edit never reaches disk.
    pub fn take_pending_save(&mut self) -> bool {
        self.tunnel_save.take().is_some()
    }

    /// As edited, when it differs from what's stored. Untouched DNS text keeps
    /// the stored rows (and their ids) as they are.
    pub fn draft(&self, cx: &App) -> Option<GlobalSettings> {
        let mut g = self.saved.clone();
        g.user_agent = self.user_agent.read(cx).value().trim().to_string();
        let dns = self.dns.read(cx).value();
        if dns != draft::hosts_text(&g.dns_overrides) {
            g.dns_overrides = draft::hosts_rows(&dns, &g.dns_overrides);
        }
        g.system_env_allowlist = parse_names(&self.env.read(cx).value());
        g.proxy = self.proxy.read(cx).value().trim().to_string();
        g.skip_certificate_check = self.skip_certs;
        (g != self.saved).then_some(g)
    }
}
