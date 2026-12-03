//! Environments on the app side: the `env` select in the title bar and the
//! "Environments" screen (`env_screen.rs`) that edits them.

use gpui_kit::component::{
    searchable_list::SearchableVec,
    select::{SelectEvent, SelectState},
    IndexPath,
};
use gpui_kit::*;
use yuki_core::{Environment, EnvironmentKind};

use crate::{
    env_screen::{EnvScreen, EnvsChanged},
    vars::Origin,
    workspace::Yuki,
};

impl Yuki {
    /// Rebuild the title select from `envs`, keeping `active` (or the current
    /// pick) selected; with neither, the first personal env.
    pub(crate) fn set_envs(
        &mut self,
        envs: &[Environment],
        active: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keep = active.or_else(|| self.env_id(cx));
        let personal: Vec<_> = envs
            .iter()
            .filter(|e| e.kind == EnvironmentKind::Personal)
            .collect();
        let mut names = vec![SharedString::from(t!("No environment").into_owned())];
        names.extend(personal.iter().map(|e| SharedString::from(e.name.clone())));
        self.env_ids = std::iter::once(None)
            .chain(personal.iter().map(|e| Some(e.id.clone())))
            .collect();
        // Requests usually depend on one: default to the first personal env.
        let ix = keep
            .and_then(|id| self.env_ids.iter().position(|e| e.as_deref() == Some(&id)))
            .unwrap_or(if personal.is_empty() { 0 } else { 1 });
        let env = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(names),
                Some(IndexPath::new(ix)),
                window,
                cx,
            )
        });
        self.env_sub = Some(cx.subscribe_in(
            &env,
            window,
            |this, _, _: &SelectEvent<SearchableVec<SharedString>>, _, cx| this.reresolve(cx),
        ));
        self.env = Some(env);
    }

    pub(crate) fn env_id(&self, cx: &App) -> Option<String> {
        let ix = self.env.as_ref()?.read(cx).selected_index(cx)?.row;
        self.env_ids.get(ix).cloned().flatten()
    }

    /// Color of the active environment, if it has one.
    pub fn active_env_color(&self, cx: &App) -> Option<Hsla> {
        let id = self.env_id(cx)?;
        let env = self
            .data
            .as_ref()?
            .environments
            .iter()
            .find(|e| e.id == id)?;
        crate::ui::env_color(&env.color)
    }

    /// Every open request re-resolves its variables (env picked or edited).
    fn reresolve(&mut self, cx: &mut Context<Self>) {
        let env_id = self.env_id(cx);
        for tab in &self.tabs {
            tab.update(cx, |e, cx| e.set_env(env_id.clone(), cx));
        }
        if let Some((scope, _)) = &self.scope {
            scope.update(cx, |s, cx| s.set_env(env_id.clone(), cx));
        }
        cx.notify();
    }

    /// ⌘-click on a `{{ }}` or `:name` chip.
    pub fn go_to_origin(&mut self, origin: &Origin, window: &mut Window, cx: &mut Context<Self>) {
        match origin {
            Origin::Request(id) => self.open_request(id, window, cx),
            Origin::PathParam(name) => {
                if let Some(e) = self.active_editor().cloned() {
                    e.update(cx, |e, cx| e.reveal_param(name, window, cx));
                }
            }
            Origin::Folder { id, var } => {
                self.open_scope(Some(id.clone()), Some(var.clone()), window, cx)
            }
            Origin::Env { global, var } => self.open_envs(Some(var.clone()), *global, window, cx),
        }
    }

    /// Show the "Environments" screen on the active environment (global when
    /// none, or with `global`); `add` starts a variable with that name there.
    pub fn open_envs(
        &mut self,
        add: Option<String>,
        global: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ws) = self.ws.as_ref().map(|w| w.id.clone()) else {
            return;
        };
        self.close_settings(window, cx);
        let active = self.env_id(cx).filter(|_| !global);
        let pick = move |envs: &[Environment]| {
            active
                .as_ref()
                .and_then(|id| envs.iter().position(|e| &e.id == id))
                .or_else(|| envs.iter().position(|e| e.kind == EnvironmentKind::Global))
                .unwrap_or(0)
        };
        if let Some((screen, _)) = &self.env_screen {
            let screen = screen.clone();
            if let Some(key) = add {
                screen.update(cx, |s, cx| {
                    let ix = pick(&s.envs);
                    if ix != s.selected {
                        s.select(ix, window, cx);
                    }
                    s.add_var(&key, window, cx)
                });
            }
            return;
        }
        let backend = self.backend.clone();
        let task = cx.background_spawn({
            let ws = ws.clone();
            async move { backend.environments(&ws) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let envs = task.await;
            _ = this.update_in(cx, |this, window, cx| match envs {
                Ok(envs) => {
                    let ix = pick(&envs);
                    let backend = this.backend.clone();
                    let screen = cx.new(|cx| EnvScreen::new(backend, ws, envs, ix, window, cx));
                    let sub = cx.subscribe_in(&screen, window, Self::envs_changed);
                    match add {
                        Some(key) => screen.update(cx, |s, cx| s.add_var(&key, window, cx)),
                        None => {
                            let focus = screen.read(cx).focus.clone();
                            focus.focus(window, cx);
                        }
                    }
                    this.env_screen = Some((screen, sub));
                    cx.notify();
                }
                Err(e) => {
                    this.status = t!("failed to read environments: %{e}", e = e)
                        .into_owned()
                        .into();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn close_envs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((screen, _sub)) = self.env_screen.take() {
            screen.update(cx, |s, cx| s.flush(cx));
            self.focus_active(window, cx);
            cx.notify();
        }
    }

    fn envs_changed(
        &mut self,
        _: &Entity<EnvScreen>,
        ev: &EnvsChanged,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(data) = self.data.as_mut() {
            data.environments = ev.envs.clone();
        }
        self.set_envs(&ev.envs, ev.activate.clone(), window, cx);
        self.reresolve(cx);
    }

    /// Quit: write a pending env edit synchronously.
    pub(crate) fn flush_envs_blocking(&self, cx: &App) {
        if let Some((screen, _)) = &self.env_screen {
            screen.read(cx).flush_blocking(cx);
        }
    }

    /// The open environments screen catches up with the disk (see `EnvScreen::reload`).
    pub(crate) fn reload_env_screen(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some((screen, _)), Some(ws)) = (&self.env_screen, self.ws.as_ref()) else {
            return;
        };
        let (screen, ws, backend) = (screen.downgrade(), ws.id.clone(), self.backend.clone());
        let task = cx.background_spawn(async move { backend.environments(&ws) });
        cx.spawn_in(window, async move |_, cx| {
            if let Ok(envs) = task.await {
                _ = screen.update_in(cx, |s, window, cx| s.reload(envs, window, cx));
            }
        })
        .detach();
    }
}
