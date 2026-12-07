use std::cell::Cell;

use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Icon, IndexPath};
use gpui_kit::{prelude::FluentBuilder as _, *};

use crate::{moving::Dest, workspace::Yuki, *};

#[derive(Clone, PartialEq)]
pub enum Kind {
    /// ⌘P — jump to a request.
    Requests,
    /// ⌘⇧P — every app action.
    Commands,
    /// ⌘O — pick a workspace (this window or a new one, per settings → general).
    Workspaces,
    /// ⌘⇧O — the same pick, the other way.
    NewWindow,
    /// Pick the destination folder of this item.
    Move(SharedString),
    /// "+ from cluster": the kube contexts, `(name, current)`.
    ForwardContexts(Vec<(String, bool)>),
    /// Then that context's services (`forward_pick.rs`).
    ForwardServices(String),
}

/// What confirming row `i` does. Rows with an `Action` dispatch it themselves;
/// the rest are handled by `Yuki::palette_confirm`.
#[derive(Clone)]
pub enum Target {
    Action,
    Request(SharedString),
    Workspace(String),
    Window(String),
    MoveTo {
        item: SharedString,
        folder: Option<String>,
    },
    /// A line to read (loading, an error); confirming it does nothing.
    Note,
    ForwardContext(String),
    ForwardSvc {
        context: String,
        ix: usize,
    },
    ForwardReload(String),
}

/// `alt` = ⌘⇧O: the opposite of settings → general's choice.
fn target(id: String, alt: bool, cx: &App) -> Target {
    if crate::prefs::Prefs::new_window(alt, cx) {
        Target::Window(id)
    } else {
        Target::Workspace(id)
    }
}

fn workspace_title(alt: bool, cx: &App) -> String {
    if crate::prefs::Prefs::new_window(alt, cx) {
        t!("Open workspace in new window…").into_owned()
    } else {
        t!("Switch workspace…").into_owned()
    }
}

/// Row pitch of the command list (text line + row padding).
const ROW_H: f32 = 28.;
/// Request rows: name, then folder breadcrumbs + route (measured pitch).
const REQUEST_ROW_H: f32 = 41.;

pub struct Palette {
    pub kind: Kind,
    pub state: Entity<CommandState>,
    pub items: Vec<CommandItem>,
    pub targets: Vec<Target>,
    /// Rows still loading: rebuilt when they arrive.
    pub pending: bool,
    /// Wrapped lines beyond one per row (a long error): room in the height.
    pub extra_rows: usize,
    _rows: Subscription,
}

impl Palette {
    pub fn new(
        kind: Kind,
        items: Vec<(CommandItem, Target)>,
        window: &mut Window,
        cx: &mut Context<Yuki>,
    ) -> Self {
        let state = cx.new(|cx| CommandState::new(window, cx));
        state.update(cx, |s, cx| s.focus(window, cx));
        // The list height follows the match count, which only the state knows
        // and which changes as you type. Re-render only when the count moves:
        // the state notifies on every host render, so an unconditional notify
        // would loop.
        let seen = Cell::new(usize::MAX);
        let _rows = cx.observe(&state, move |_, state, cx| {
            let n = state.read(cx).matched_count();
            if seen.replace(n) != n {
                cx.notify();
            }
        });
        let (items, targets) = items.into_iter().unzip();
        Self {
            kind,
            state,
            items,
            targets,
            pending: false,
            extra_rows: 0,
            _rows,
        }
    }

    pub fn render(&self, cx: &mut Context<Yuki>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let on_confirm = this.clone();
        let placeholder = match &self.kind {
            Kind::Requests => t!("Go to request…"),
            Kind::Commands => t!("Run command…"),
            Kind::Workspaces => workspace_title(false, cx).into(),
            Kind::NewWindow => workspace_title(true, cx).into(),
            Kind::Move(_) => t!("Move to…"),
            Kind::ForwardContexts(_) => t!("Forward from which kube context…"),
            Kind::ForwardServices(ctx) => t!("Add a service of %{ctx}…", ctx = ctx),
        };
        let theme = cx.theme();
        // Backdrop: a click outside dismisses, like Zed's modals.
        div()
            .id("palette-backdrop")
            .absolute()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(72.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close_palette(window, cx)),
            )
            .child(
                div()
                    .id("palette")
                    .w(px(560.))
                    // Height follows the list (capped below); a fixed height left
                    // a dead band under short lists.
                    .h_auto()
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius_lg)
                    .shadow_lg()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        Command::new(&self.state)
                            .items(self.items.iter().cloned())
                            .placeholder(placeholder.into_owned())
                            .bordered(false)
                            .max_h(px(list_height(
                                self.state.read(cx).matched_count() + self.extra_rows,
                                if self.kind == Kind::Requests {
                                    REQUEST_ROW_H
                                } else {
                                    ROW_H
                                },
                            )))
                            .on_confirm(move |ix: IndexPath, window, cx| {
                                _ = on_confirm.update(cx, |this, cx| {
                                    this.palette_confirm(ix.row, window, cx)
                                });
                            })
                            .on_cancel(move |window, cx| {
                                _ = this.update(cx, |this, cx| this.close_palette(window, cx));
                            }),
                    ),
            )
    }
}

impl Yuki {
    pub(crate) fn open_palette(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let items: Vec<(CommandItem, Target)> = match &kind {
            // Every request, not just the sidebar's visible rows: a collapsed
            // folder must not hide its requests from the finder.
            Kind::Requests => self
                .data
                .as_ref()
                .map(|d| {
                    crate::tree::rows(&d.folders, &d.requests, &Default::default(), None)
                        .into_iter()
                        .filter(|r| r.method.is_some())
                        .map(|r| {
                            let label =
                                format!("{}  {}", r.method.as_deref().unwrap_or(""), r.name);
                            // The URL is searchable too: names often don't say the path.
                            let url = d.requests.iter().find(|q| q.id == r.id.as_ref());
                            let path =
                                SharedString::from(url.map_or("", |q| route(&q.url)).to_owned());
                            // Breadcrumbs like the title bar's; a folder name finds its requests.
                            let folders = crate::tree::folder_path(
                                &d.folders,
                                url.and_then(|q| q.folder_id.as_deref()),
                            );
                            let crumbs = SharedString::from(folders.join(" / "));
                            let (method, name) = (r.method.clone().unwrap_or_default(), r.name);
                            let item = CommandItem::new()
                                .label(label)
                                .keywords(url.map(|q| q.url.clone()).into_iter().chain(folders))
                                .child(move |_, cx| {
                                    let theme = cx.theme();
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            h_flex()
                                                .gap_2()
                                                .child(div().flex_none().child(method.clone()))
                                                .child(
                                                    div().min_w_0().truncate().child(name.clone()),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .h_4()
                                                .min_w_0()
                                                .gap_3()
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .when(!crumbs.is_empty(), |s| {
                                                    s.child(
                                                        div()
                                                            .min_w_0()
                                                            .truncate()
                                                            .child(crumbs.clone()),
                                                    )
                                                })
                                                .child(
                                                    div()
                                                        .min_w_0()
                                                        .truncate()
                                                        .font_family(theme.mono_font_family.clone())
                                                        .child(path.clone()),
                                                ),
                                        )
                                });
                            (item, Target::Request(r.id))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            Kind::Commands => {
                let action = |label: &str, a: Box<dyn Action>| {
                    (
                        CommandItem::new().label(label.to_string()).action(a),
                        Target::Action,
                    )
                };
                vec![
                    action(&t!("Send request"), Box::new(Send)),
                    action(&t!("Save"), Box::new(Save)),
                    action(&t!("New request"), Box::new(NewRequest)),
                    action(&t!("New folder"), Box::new(NewFolder)),
                    action(&t!("Rename request"), Box::new(RenameItem)),
                    action(&t!("Duplicate request"), Box::new(DuplicateItem)),
                    action(&t!("Copy as cURL"), Box::new(CopyAsCurl)),
                    action(&t!("Copy for LLM"), Box::new(CopyForLlm)),
                    action(&t!("Move request to…"), Box::new(MoveItem)),
                    action(&t!("Delete request"), Box::new(DeleteItem)),
                    action(&t!("Close tab"), Box::new(CloseTab)),
                    action(&t!("Toggle sidebar"), Box::new(ToggleSidebar)),
                    action(
                        &t!("Response beside / below the request"),
                        Box::new(ToggleLayout),
                    ),
                    action("Git: commit, branches, pull/push…", Box::new(ToggleGit)),
                    action(
                        &t!("Toolbox: base64, jwt, hash, password, qr…"),
                        Box::new(crate::ToggleToolbox),
                    ),
                    action(
                        &t!("Webhook inbox: receive requests on a public url…"),
                        Box::new(crate::ToggleInbox),
                    ),
                    action(&t!("Environments and variables…"), Box::new(OpenEnvs)),
                    action(
                        &t!("Port forwards: kubectl and ssh to localhost…"),
                        Box::new(crate::ToggleForwards),
                    ),
                    action(&t!("Settings…"), Box::new(OpenSettings)),
                    action(&t!("Check for updates…"), Box::new(CheckUpdates)),
                    action(&t!("About Yuki"), Box::new(OpenAbout)),
                    action(&t!("Connect an AI agent (MCP)…"), Box::new(OpenMcp)),
                    action(&t!("Go to request…"), Box::new(OpenRequests)),
                    action(&workspace_title(false, cx), Box::new(OpenWorkspaces)),
                    action(&workspace_title(true, cx), Box::new(OpenWorkspaceInWindow)),
                    action(&t!("Report a bug…"), Box::new(ReportBug)),
                    action(&t!("Open folder as workspace…"), Box::new(OpenFolder)),
                    action(&t!("Import collection…"), Box::new(ImportCollection)),
                    action(&t!("Export workspace…"), Box::new(ExportWorkspace)),
                    action(&t!("Import workspaces from Voleeo"), Box::new(ImportVoleeo)),
                ]
            }
            Kind::Workspaces => {
                let current = self.ws.as_ref().map(|w| w.id.as_str());
                let open = CommandItem::new()
                    .label(t!("+ open folder…").into_owned())
                    .icon(Icon::empty())
                    .action(Box::new(OpenFolder));
                let import = CommandItem::new()
                    .label(t!("+ import collection…").into_owned())
                    .icon(Icon::empty())
                    .action(Box::new(ImportCollection));
                self.workspaces
                    .iter()
                    .map(|w| {
                        // The paw marks where you are (same as the welcome
                        // list); others get an empty icon so labels line up.
                        let icon = if current == Some(w.id.as_str()) {
                            Icon::new(assets::IconName::PawPrint)
                        } else {
                            Icon::empty()
                        };
                        let item = CommandItem::new().label(w.name.clone()).icon(icon);
                        (item, target(w.id.clone(), false, cx))
                    })
                    .chain([(open, Target::Action), (import, Target::Action)])
                    .collect()
            }
            // The open one is already in this window: not offered.
            Kind::NewWindow => {
                let current = self.ws.as_ref().map(|w| w.id.as_str());
                self.workspaces
                    .iter()
                    .filter(|w| current != Some(w.id.as_str()))
                    .map(|w| {
                        let item = CommandItem::new().label(w.name.clone());
                        (item, target(w.id.clone(), true, cx))
                    })
                    .collect()
            }
            Kind::Move(item) => self.move_targets(item),
            Kind::ForwardContexts(list) => Self::context_items(list),
            Kind::ForwardServices(ctx) => self.service_items(ctx, cx),
        };
        let (pending, extra_rows) = match &kind {
            Kind::ForwardServices(ctx) => (
                Self::services_pending(ctx, cx),
                Self::services_extra_rows(ctx, cx),
            ),
            _ => (false, 0),
        };
        let mut palette = Palette::new(kind, items, window, cx);
        palette.pending = pending;
        palette.extra_rows = extra_rows;
        self.palette = Some(palette);
        cx.notify();
    }

    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn palette_confirm(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let target = self
            .palette
            .as_ref()
            .and_then(|p| p.targets.get(row).cloned());
        // These keep the palette open: several services in a row.
        match target {
            Some(Target::Note) => return,
            Some(Target::ForwardSvc { context, ix }) => {
                return self.add_service(&context, ix, row, cx);
            }
            Some(Target::ForwardReload(ctx)) => {
                crate::forwards::entity(cx).update(cx, |f, cx| f.load_services(&ctx, true, cx));
                return self.open_palette(Kind::ForwardServices(ctx), window, cx);
            }
            _ => {}
        }
        self.close_palette(window, cx);
        match target {
            Some(Target::Request(id)) => self.open_request(&id, window, cx),
            Some(Target::Workspace(id)) => {
                if let Some(ws) = self.workspaces.iter().find(|w| w.id == id).cloned() {
                    self.open_workspace(ws, window, cx);
                }
            }
            // Deferred: the new window must not open while this one is mid-update.
            Some(Target::Window(id)) => cx.defer(move |cx| crate::windows::open_new(id, cx)),
            Some(Target::MoveTo { item, folder }) => {
                self.move_item(item, Dest::Into(folder), window, cx)
            }
            Some(Target::ForwardContext(ctx)) => {
                self.open_palette(Kind::ForwardServices(ctx), window, cx)
            }
            Some(Target::Action) | None => {}
            Some(Target::Note | Target::ForwardSvc { .. } | Target::ForwardReload(_)) => {}
        }
    }
}

/// Exactly the visible rows (plus list padding), capped; room for the
/// "no results" line when nothing matches.
fn list_height(rows: usize, row_h: f32) -> f32 {
    if rows == 0 {
        44.
    } else {
        (rows as f32 * row_h + 8.).min(420.)
    }
}

/// The route of a URL: what follows the host or a leading `{{ BASE }}`.
fn route(url: &str) -> &str {
    let rest = match url.find("://") {
        Some(i) => &url[i + 3..],
        None if url.starts_with("{{") => return url.find("}}").map_or(url, |i| &url[i + 2..]),
        None => return url,
    };
    rest.find('/').map_or("", |i| &rest[i..])
}

#[cfg(test)]
mod tests {
    #[test]
    fn route() {
        for (url, want) in [
            ("https://api.x.com/v1/users", "/v1/users"),
            ("http://{{ HOST }}/a/:id", "/a/:id"),
            ("https://api.x.com", ""),
            ("{{ BASE }}/api/merchant", "/api/merchant"),
            ("/merchant-group", "/merchant-group"),
        ] {
            assert_eq!(super::route(url), want, "{url}");
        }
    }
}
