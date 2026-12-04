//! Inbox panel, the received side: one row per request, and the one picked —
//! meta line, body (highlighted, read-only) or headers (selectable), actions.

use gpui_kit::base::SelectableText;
use gpui_kit::component::{h_flex, input::Editor, v_flex, ActiveTheme as _};
use gpui_kit::{prelude::FluentBuilder as _, *};
use yuki_inbox::Received;

use crate::{
    inbox::{Inbox, Tab},
    ui,
    workspace::Yuki,
};

/// `POST /hook?x=1        14:02:11`
pub(crate) fn list_row(n: u64, r: &Received, selected: bool, cx: &mut Context<Yuki>) -> AnyElement {
    let theme = cx.theme();
    let (hover, lit) = (theme.list_hover, theme.list_active);
    h_flex()
        .id(("inbox-row", n as usize))
        .px_3()
        .py_0p5()
        .gap_2()
        .cursor_pointer()
        .when(selected, |d| d.bg(lit))
        .hover(move |s| s.bg(hover))
        .child(
            div()
                .flex_none()
                .text_color(ui::method_color(&r.method, cx))
                .child(r.method.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(r.target.clone()),
        )
        .child(
            div()
                .flex_none()
                .text_color(ui::faint(cx))
                .child(r.at.format("%H:%M:%S").to_string()),
        )
        .on_click(cx.listener(move |this, _, window, cx| this.inbox_select(n, window, cx)))
        .into_any_element()
}

fn link(id: &'static str, label: String, active: bool, cx: &Context<Yuki>) -> Stateful<Div> {
    let (fg, muted) = (cx.theme().foreground, cx.theme().muted_foreground);
    div()
        .id(id)
        .py_0p5()
        .cursor_pointer()
        .text_color(if active { fg } else { muted })
        .when(active, |d| d.border_b_1().border_color(fg))
        .hover(move |s| s.text_color(fg))
        .child(label)
}

/// `14:02:11 · 55 B · json`, body/headers tabs and actions, then the tab.
pub(crate) fn detail(
    ib: &Inbox,
    r: &Received,
    replay: bool,
    cx: &mut Context<Yuki>,
) -> impl IntoElement {
    let kind = r
        .headers
        .iter()
        .find(|(k, _)| k == "content-type")
        .and_then(|(_, v)| v.split(';').next()?.rsplit('/').next())
        .map(str::to_string);
    let mut meta = vec![
        r.at.format("%H:%M:%S").to_string(),
        ui::human_bytes(r.body.len() as u32),
    ];
    meta.extend(kind);
    if r.truncated {
        meta.push(t!("cut at 1 MB").into_owned());
    }
    let tabs = h_flex()
        .gap_3()
        .child(
            link(
                "inbox-tab-body",
                t!("body").into_owned(),
                ib.tab == Tab::Body,
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| this.inbox_tab(Tab::Body, cx))),
        )
        .child(
            link(
                "inbox-tab-headers",
                format!("{} {}", t!("headers"), r.headers.len()),
                ib.tab == Tab::Headers,
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| this.inbox_tab(Tab::Headers, cx))),
        )
        .child(div().flex_1())
        .child(
            link("inbox-curl", "cURL".into(), false, cx)
                .on_click(cx.listener(|this, _, _, cx| this.inbox_copy_curl(cx))),
        )
        .child(
            link("inbox-save", t!("save").into_owned(), false, cx)
                .on_click(cx.listener(|this, _, window, cx| this.inbox_save(window, cx))),
        )
        .when(replay, |d| {
            d.child(
                link("inbox-replay", t!("▸ replay").into_owned(), false, cx)
                    .on_click(cx.listener(|this, _, _, cx| this.inbox_replay(cx))),
            )
        });
    let faint = ui::faint(cx);
    let body: AnyElement = match ib.tab {
        Tab::Body if r.body.is_empty() => div()
            .px_3()
            .text_color(faint)
            .child(t!("no body").into_owned())
            .into_any_element(),
        Tab::Body => div()
            .flex_1()
            .min_h_0()
            .px_1()
            .child(
                Editor::new(&ib.body_view)
                    .appearance(false)
                    .readonly(true)
                    .h_full(),
            )
            .into_any_element(),
        // One selectable run per header, in reading order: drag across them
        // and ⌘C. Focus moves to the root on press, or ⌘C goes to an input.
        Tab::Headers => v_flex()
            .id("inbox-headers")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    let focus = this.focus.clone();
                    focus.focus(window, cx);
                }),
            )
            // `SelectableText` never asks for a frame while dragging.
            .on_mouse_move(|e, window, _| {
                if e.dragging() {
                    window.refresh()
                }
            })
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_3()
            .gap_0p5()
            .children(r.headers.iter().enumerate().map(|(ix, (k, v))| {
                SelectableText::new(("inbox-header", ix), format!("{k}: {v}"))
                    .document_order(ix as u64)
            }))
            .into_any_element(),
    };
    v_flex()
        .size_full()
        .gap_2()
        .pt_2()
        .pb_2()
        .child(div().px_3().text_color(faint).child(meta.join(" · ")))
        .child(div().px_3().child(tabs))
        .child(body)
}
