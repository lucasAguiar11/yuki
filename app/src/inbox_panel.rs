//! Right panel (⌘⇧I): the webhook inbox. Local and public URL, the reply and
//! the replay base on top; under them the received side (`inbox_detail.rs`).

use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    v_flex, ActiveTheme as _, Sizable as _,
};
use gpui_kit::*;

use crate::{
    inbox::{Inbox, Public},
    inbox_detail::{detail, list_row},
    ui,
    workspace::Yuki,
    ToggleInbox,
};

pub(crate) fn on_actions(el: Div, cx: &mut Context<Yuki>) -> Div {
    el.on_action(cx.listener(|this, _: &ToggleInbox, _, cx| {
        this.inbox_panel = !this.inbox_panel;
        this.vars_panel = false;
        this.git_panel = false;
        this.toolbox = None;
        this.forward_panel = false;
        cx.notify();
    }))
}

pub fn render(yuki: &Yuki, cx: &mut Context<Yuki>) -> impl IntoElement {
    let content = match &yuki.inbox {
        None => idle(cx),
        Some(ib) => listening(ib, cx),
    };
    let theme = cx.theme();
    v_flex()
        .size_full()
        .bg(theme.sidebar)
        .text_xs()
        .font_family(theme.mono_font_family.clone())
        .child(
            h_flex()
                .h(px(30.))
                .flex_none()
                .px_3()
                .text_color(theme.muted_foreground)
                .child(div().flex_1().child(t!("inbox").into_owned()))
                .child(crate::status_panels::close(
                    "inbox-close",
                    crate::ToggleInbox,
                    cx,
                )),
        )
        .child(content)
}

fn idle(cx: &mut Context<Yuki>) -> AnyElement {
    v_flex()
        .px_3()
        .gap_3()
        .child(div().text_color(cx.theme().muted_foreground).child(
            t!("receive webhooks: a local url, and a public one through a tunnel.").into_owned(),
        ))
        .child(
            h_flex().child(
                Button::new("inbox-listen")
                    .small()
                    .outline()
                    .label(t!("▸ listen").into_owned())
                    .on_click(cx.listener(|this, _, window, cx| this.inbox_listen(window, cx))),
            ),
        )
        .into_any_element()
}

fn listening(ib: &Inbox, cx: &mut Context<Yuki>) -> AnyElement {
    let tunnel_button = |id: &'static str, label: String, cx: &mut Context<Yuki>| {
        h_flex()
            .child(
                Button::new(id)
                    .xsmall()
                    .outline()
                    .label(label)
                    .on_click(cx.listener(|this, _, _, cx| this.inbox_public(cx))),
            )
            .into_any_element()
    };
    let public = match &ib.public {
        Public::Off => tunnel_button("inbox-public", t!("▸ public url").into_owned(), cx),
        Public::Starting => div()
            .text_color(ui::faint(cx))
            .child(t!("opening tunnel…").into_owned())
            .into_any_element(),
        Public::Up(url) => copy_text("inbox-public-url", url.clone(), cx.theme().blue, cx),
        Public::Failed(msg) => v_flex()
            .gap_1()
            .child(div().text_color(cx.theme().red).child(msg.clone()))
            .child(tunnel_button("inbox-retry", t!("▸ retry").into_owned(), cx))
            .into_any_element(),
    };
    let stop = Button::new("inbox-stop")
        .xsmall()
        .ghost()
        .label(t!("■ stop").into_owned())
        .on_click(cx.listener(|this, _, _, cx| this.inbox_stop(cx)));
    let fg = cx.theme().foreground;
    let top = v_flex()
        .px_3()
        .pb_3()
        .gap_2()
        .child(
            row(t!("local").into_owned(), cx)
                .child(copy_text("inbox-local-url", ib.local_url(), fg, cx))
                .child(div().flex_1())
                .child(stop),
        )
        .child(
            row(t!("public").into_owned(), cx)
                .child(div().flex_1().min_w_0().child(public))
                .child(channel(ib, cx)),
        )
        .child(
            row(t!("reply").into_owned(), cx)
                .child(
                    div()
                        .w(px(52.))
                        .flex_none()
                        .child(Input::new(&ib.reply_status).xsmall()),
                )
                .child(div().text_color(ui::faint(cx)).child(t!("status").into_owned())),
        )
        .child(
            row(String::new(), cx).child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(Input::new(&ib.reply_body).xsmall())
                    .child(div().text_color(ui::faint(cx)).child(
                        t!("{{body.field}} or {{query.name}} puts a value of the request in the reply, for providers that ask for a challenge back.").into_owned(),
                    )),
            ),
        )
        .child(
            row(t!("replay to").into_owned(), cx).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&ib.replay_to).xsmall()),
            ),
        );
    let shown = ib.shown();
    let shown_n = shown.map(|(n, _)| *n);
    let rows: Vec<AnyElement> = ib
        .items
        .iter()
        .rev()
        .map(|(n, r)| list_row(*n, r, Some(*n) == shown_n, cx))
        .collect();
    let border = cx.theme().border;
    let list = if rows.is_empty() {
        div()
            .px_3()
            .py_2()
            .text_color(ui::faint(cx))
            .child(t!("waiting for requests…").into_owned())
            .into_any_element()
    } else {
        v_flex()
            .id("inbox-list")
            .max_h(px(180.))
            .overflow_y_scroll()
            .py_1()
            .children(rows)
            .into_any_element()
    };
    let replay = !ib.replay_to.read(cx).value().trim().is_empty();
    v_flex()
        .flex_1()
        .min_h_0()
        .child(top)
        .child(
            div()
                .flex_none()
                .border_t_1()
                .border_color(border)
                .child(list),
        )
        .children(shown.map(|(_, r)| {
            v_flex()
                .flex_1()
                .min_h_0()
                .border_t_1()
                .border_color(border)
                .child(detail(ib, r, replay, cx))
        }))
        .into_any_element()
}

/// `[ngrok]` — the tunnel behind the public URL: the one running (or last
/// run), else the one ▸ public url would start.
fn channel(ib: &Inbox, cx: &Context<Yuki>) -> impl IntoElement {
    let name = ib
        .via
        .clone()
        .unwrap_or_else(|| cx.global::<crate::prefs::Prefs>().tunnel.kind.name());
    let theme = cx.theme();
    div()
        .flex_none()
        .px_1p5()
        .rounded_sm()
        .border_1()
        .border_color(theme.border)
        .text_color(theme.muted_foreground)
        .child(name)
}

/// `label   …` — a fixed label column, then whatever the row holds.
fn row(label: String, cx: &Context<Yuki>) -> Div {
    h_flex().gap_2().items_center().child(
        div()
            .w(px(64.))
            .flex_none()
            .text_color(ui::faint(cx))
            .child(label),
    )
}

fn copy_text(id: &'static str, text: String, color: Hsla, cx: &mut Context<Yuki>) -> AnyElement {
    let fg = cx.theme().foreground;
    div()
        .id(id)
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .cursor_pointer()
        .text_color(color)
        .hover(move |s| s.text_color(fg))
        .child(text.clone())
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            this.status = t!("%{label} copied", label = t!("url")).into_owned().into();
            cx.notify();
        }))
        .into_any_element()
}
