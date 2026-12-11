//! Status line, after the hints: one icon per panel or screen, lit while it's
//! open, its shortcut in the tooltip. The inbox's carries a green dot while it
//! listens, panel open or not.

use gpui_kit::component::{
    h_flex, tooltip::Tooltip, ActiveTheme as _, Icon, IconName, Sizable as _,
};
use gpui_kit::{prelude::FluentBuilder as _, *};

use crate::{
    forwards::{self, State},
    inbox::Public,
    workspace::Yuki,
    OpenEnvs, ToggleEditor, ToggleForwards, ToggleGit, ToggleInbox, ToggleSidebar, ToggleToolbox,
    ToggleVars,
};

/// Icon, open (`None` = not offered now), tooltip, what a click dispatches.
type Item = (Icon, Option<bool>, String, Box<dyn Action>);

/// `range` picks which of them (sidebar, request, vars, envs, git, tools,
/// inbox, forwards).
pub fn render(yuki: &Yuki, range: std::ops::Range<usize>, cx: &App) -> impl IntoElement {
    let editor_open = yuki.active_editor().map(|e| e.read(cx).editor_open);
    let inbox_tip = match &yuki.inbox {
        None => t!("webhook inbox ⌘⇧I").into_owned(),
        Some(ib) => {
            let url = match &ib.public {
                Public::Up(url) => url.clone(),
                _ => ib.local_url(),
            };
            t!(
                "webhook inbox ⌘⇧I · listening on %{url} · %{n} received",
                url = url,
                n = ib.items.len()
            )
            .into_owned()
        }
    };
    // Forwards run app-wide: the dot counts every workspace's.
    let (up, trouble) = {
        let runs = &forwards::entity(cx).read(cx).runs;
        let up = runs.values().filter(|r| r.state == State::Up).count();
        let trouble = runs.values().any(|r| {
            matches!(
                r.state,
                State::Retrying(_) | State::Failed(_) | State::Busy(_)
            )
        });
        (up, trouble)
    };
    let forwards_tip = if up == 0 {
        t!("port forwards ⌘⇧F").into_owned()
    } else {
        t!("port forwards ⌘⇧F · %{n} up", n = up).into_owned()
    };
    let items: [Item; 8] = [
        (
            IconName::PanelLeft.into(),
            Some(yuki.sidebar),
            t!("sidebar ⌘B").into_owned(),
            Box::new(ToggleSidebar),
        ),
        // Only with a request open: it's that tab's editor.
        (
            Icon::new(assets::IconName::SquarePen),
            editor_open,
            t!("request editor ⌘E").into_owned(),
            Box::new(ToggleEditor),
        ),
        (
            Icon::new(assets::IconName::Variable),
            Some(yuki.vars_panel),
            t!("variables ⌘⇧E").into_owned(),
            Box::new(ToggleVars),
        ),
        (
            IconName::Globe.into(),
            Some(yuki.env_screen.is_some()),
            t!("environments ⌘⌥E").into_owned(),
            Box::new(OpenEnvs),
        ),
        (
            Icon::new(assets::IconName::GitBranch),
            Some(yuki.git_panel),
            t!("git ⌘⇧G").into_owned(),
            Box::new(ToggleGit),
        ),
        (
            Icon::new(assets::IconName::Wrench),
            Some(yuki.toolbox.is_some()),
            t!("toolbox ⌘⇧T").into_owned(),
            Box::new(ToggleToolbox),
        ),
        (
            Icon::new(assets::IconName::Webhook),
            Some(yuki.inbox_panel),
            inbox_tip,
            Box::new(ToggleInbox),
        ),
        (
            Icon::new(assets::IconName::Cable),
            Some(yuki.forward_panel),
            forwards_tip,
            Box::new(ToggleForwards),
        ),
    ];
    let theme = cx.theme();
    let (fg, muted, lit, radius, green) = (
        theme.foreground,
        theme.muted_foreground,
        theme.secondary,
        theme.radius,
        theme.green,
    );
    let listening = yuki.inbox.is_some();
    let yellow = theme.yellow;
    h_flex().gap_0p5().children(
        items
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.contains(i))
            .filter_map(|(i, (icon, open, tip, action))| {
                let open = open?;
                let tip = SharedString::from(tip);
                let dot = match i {
                    6 if listening => Some(green),
                    7 if trouble => Some(yellow),
                    7 if up > 0 => Some(green),
                    _ => None,
                };
                Some(
                    div()
                        .id(("panel-icon", i))
                        .relative()
                        .p_0p5()
                        .rounded(radius)
                        .cursor_pointer()
                        .text_color(if open { fg } else { muted })
                        .when(open, |d| d.bg(lit))
                        .hover(move |s| s.text_color(fg))
                        .child(icon.xsmall())
                        .when_some(dot, |d, color| {
                            d.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .right_0()
                                    .size(px(5.))
                                    .rounded_full()
                                    .bg(color),
                            )
                        })
                        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                        .on_click(move |_, window, cx| {
                            window.dispatch_action(action.boxed_clone(), cx)
                        }),
                )
            }),
    )
}

/// ✕ at the end of a panel's header: the panel's own toggle, like its shortcut.
pub fn close(id: &'static str, action: impl Action, cx: &App) -> impl IntoElement {
    let (muted, fg) = (cx.theme().muted_foreground, cx.theme().foreground);
    div()
        .id(id)
        .flex_none()
        .cursor_pointer()
        .text_color(muted)
        .hover(move |s| s.text_color(fg))
        .child("✕")
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}
