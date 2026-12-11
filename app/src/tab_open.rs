//! Opening and switching request tabs on `Yuki`: `open_request` (the user picks
//! one, so a screen over the center closes) vs `open_tab` (session and git
//! restores), activate/close, focus.

use gpui_kit::*;

use crate::{
    editor::{EditorChanged, RequestEditor},
    workspace::Yuki,
};

impl Yuki {
    /// The user picks a request: a screen over the center (settings…) closes.
    pub fn open_request(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_screens(window, cx);
        self.open_tab(id, window, cx);
    }

    /// Open (or select) `id`'s tab, leaving screens alone: session and git restores.
    pub(crate) fn open_tab(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.scope_active = false;
        if let Some(ix) = self.tabs.iter().position(|t| t.read(cx).saved.id == id) {
            self.active = ix;
        } else {
            let Some(req) = self
                .data
                .as_ref()
                .and_then(|d| d.requests.iter().find(|r| r.id == id))
                .cloned()
            else {
                return;
            };
            let (backend, env) = (self.backend.clone(), self.env_id(cx));
            let editor = cx.new(|cx| RequestEditor::new(backend, req, env, window, cx));
            let changed = self.git.change_of(id).is_some();
            editor.update(cx, |e, _| e.git_changed = changed);
            self._subs.push(
                cx.subscribe(&editor, |this, editor, _: &EditorChanged, cx| {
                    // Keep the sidebar/palette copy in sync with what's on disk.
                    let saved = editor.read(cx).saved.clone();
                    if let Some(r) = this
                        .data
                        .as_mut()
                        .and_then(|d| d.requests.iter_mut().find(|r| r.id == saved.id))
                    {
                        *r = saved;
                    }
                    this.refresh_rows();
                    // A save changes what git sees.
                    this.refresh_git(cx);
                    cx.notify();
                }),
            );
            // A variable changed (captured field, or a send that feeds one):
            // every open tab re-resolves its variables.
            self._subs.push(cx.subscribe_in(
                &editor,
                window,
                |this, _, _: &crate::capture_view::VarsChanged, window, cx| {
                    for tab in &this.tabs {
                        tab.update(cx, |e, cx| {
                            e.load_vars(cx);
                            e.sync_history(window, cx);
                        });
                    }
                },
            ));
            self.tabs.push(editor);
            self.active = self.tabs.len() - 1;
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn close_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.tabs.len() {
            return;
        }
        // Closing never loses edits: flush a dirty tab first.
        self.tabs[ix].update(cx, |e, cx| e.save(cx));
        let closed = self.tabs.remove(ix);
        self.discard_blank(&[closed], window, cx);
        self.active = self.active.min(self.tabs.len().saturating_sub(1));
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Closed tabs of ⌘N requests nobody filled in leave no file behind.
    pub(crate) fn discard_blank(
        &mut self,
        closed: &[Entity<crate::editor::RequestEditor>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let blank: Vec<String> = (closed.iter().map(|t| t.read(cx)))
            .filter(|e| crate::items::untouched(&e.draft(cx), &e.notes_text(cx)))
            .map(|e| e.saved.id.clone())
            .collect();
        if blank.is_empty() {
            return;
        }
        let op: crate::items::Op = Box::new(move |s, ws| {
            for id in &blank {
                s.delete_request(ws, id)?;
            }
            Ok(None)
        });
        self.mutate(false, op, window, cx);
    }

    pub fn activate_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix < self.tabs.len() {
            self.close_screens(window, cx);
            self.scope_active = false;
            self.active = ix;
            self.focus_active(window, cx);
            cx.notify();
        }
    }

    /// Settings, environments, import/export: picking a request means seeing it.
    pub(crate) fn close_screens(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_settings(window, cx);
        self.close_envs(window, cx);
        self.close_transfer(window, cx);
    }

    /// The open screen's tab label, if one is open.
    pub(crate) fn screen_label(&self) -> Option<String> {
        let label = match (&self.transfer, &self.settings, &self.env_screen) {
            (Some((v, _)), _, _)
                if v.clone()
                    .downcast::<crate::import_view::ImportScreen>()
                    .is_ok() =>
            {
                t!("import")
            }
            (Some(_), _, _) => t!("export"),
            (_, Some(_), _) => t!("settings"),
            (_, _, Some(_)) => t!("environments"),
            _ => return None,
        };
        Some(label.into_owned())
    }

    /// Keyboard-first: the active tab's URL bar owns focus, else the root.
    pub(crate) fn focus_active(&self, window: &mut Window, cx: &mut App) {
        let scope = self.scope.as_ref().filter(|_| self.scope_active);
        let handle = match (scope, self.active_editor()) {
            (Some((view, _)), _) => view.read(cx).focus.clone(),
            (None, Some(e)) => e.read(cx).url_focus(cx),
            (None, None) => self.focus.clone(),
        };
        handle.focus(window, cx);
    }
}
