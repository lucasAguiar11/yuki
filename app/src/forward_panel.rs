//! Right panel (⌘⇧F): the workspace's port forwards. One row each — state,
//! name, local port, where it leads, start/stop — a click opens it for
//! editing in place (`forward_edit.rs`); new ones from the cluster picker
//! (`forward_pick.rs`) or blank. Running them: `forwards.rs`.

use gpui_kit::component::{
    h_flex, input::Input, select::Select, tooltip::Tooltip, v_flex, ActiveTheme as _, Sizable as _,
};
use gpui_kit::{prelude::FluentBuilder as _, *};

use crate::{
    forward::{Field, PortForward, Via},
    forward_edit::label,
    forwards::{self, State},
    ui,
    workspace::Yuki,
    ToggleForwards,
};

pub(crate) fn on_actions(el: Div, cx: &mut Context<Yuki>) -> Div {
    el.on_action(cx.listener(|this, _: &ToggleForwards, _, cx| {
        this.forward_panel = !this.forward_panel;
        this.vars_panel = false;
        this.git_panel = false;
        this.toolbox = None;
        this.inbox_panel = false;
        cx.notify();
    }))
}

/// Glyph and color of a row's state: shape and color both say it.
fn glyph(state: Option<&State>, cx: &App) -> (&'static str, Hsla) {
    let t = cx.theme();
    match state {
        None => ("○", ui::faint(cx)),
        Some(State::Starting) => ("◌", t.yellow),
        Some(State::Up) => ("●", t.green),
        Some(State::Retrying(_)) => ("↻", t.yellow),
        Some(State::Failed(_)) => ("✕", t.red),
        Some(State::Busy(_)) => ("!", t.yellow),
    }
}

/// The last line that says something: what a process printed before ending.
fn last_line(msg: &str) -> String {
    msg.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default()
        .trim()
        .to_string()
}

pub fn render(yuki: &Yuki, cx: &mut Context<Yuki>) -> impl IntoElement {
    let ws = yuki.ws.as_ref().map(|w| w.id.clone()).unwrap_or_default();
    let fw = forwards::entity(cx);
    if fw.read(cx).list(&ws).is_none() {
        fw.update(cx, |f, cx| f.load(&ws, cx));
    }
    let (list, states): (Vec<PortForward>, Vec<Option<State>>) = {
        let f = fw.read(cx);
        let list = f.list(&ws).map(<[_]>::to_vec).unwrap_or_default();
        let states = list
            .iter()
            .map(|d| f.run_of(&ws, d).map(|r| r.state.clone()))
            .collect();
        (list, states)
    };
    let editing = yuki
        .forward_edit
        .as_ref()
        .filter(|e| e.ws == ws)
        .map(|e| e.ix);
    let running = states.iter().any(Option::is_some);
    let startable = list
        .iter()
        .zip(&states)
        .any(|(d, s)| s.is_none() && d.complete());

    let rows: Vec<AnyElement> = list
        .iter()
        .zip(&states)
        .enumerate()
        .map(|(ix, (def, state))| {
            let row = row(ix, def, state.as_ref(), editing == Some(ix), &ws, cx);
            match editing == Some(ix) {
                true => v_flex()
                    .child(row)
                    .child(editor(yuki, ix, cx))
                    .into_any_element(),
                false => row,
            }
        })
        .collect();

    let theme = cx.theme();
    let (muted, border, faint) = (theme.muted_foreground, theme.border, ui::faint(cx));
    let ws_all = ws.clone();
    let header =
        h_flex()
            .h(px(30.))
            .flex_none()
            .px_3()
            .gap_3()
            .text_color(muted)
            .child(div().flex_1().child(t!("port forwards").into_owned()))
            .when(startable, |h| {
                let ws = ws_all.clone();
                h.child(link("fw-start-all", t!("▸ all").into_owned(), cx).on_click(
                    move |_, _, cx| forwards::entity(cx).update(cx, |f, cx| f.start_all(&ws, cx)),
                ))
            })
            .when(running, |h| {
                let ws = ws_all.clone();
                h.child(link("fw-stop-all", t!("■ all").into_owned(), cx).on_click(
                    move |_, _, cx| forwards::entity(cx).update(cx, |f, cx| f.stop_ws(&ws, cx)),
                ))
            })
            .child(crate::status_panels::close(
                "fw-close",
                crate::ToggleForwards,
                cx,
            ));
    let body = if list.is_empty() {
        div()
            .px_3()
            .pb_2()
            .text_color(faint)
            .child(
                t!("forward a cluster service or an ssh port to localhost, for what you run locally.")
                    .into_owned(),
            )
            .into_any_element()
    } else {
        v_flex()
            .id("fw-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(rows)
            .into_any_element()
    };
    let add =
        h_flex()
            .flex_none()
            .px_3()
            .py_2()
            .gap_4()
            .border_t_1()
            .border_color(border)
            .child(
                link("fw-add-cluster", t!("+ from cluster").into_owned(), cx)
                    .on_click(cx.listener(|this, _, window, cx| this.pick_cluster(window, cx))),
            )
            .child(link("fw-add-kubectl", "+ kubectl".into(), cx).on_click(
                cx.listener(|this, _, window, cx| this.add_forward(Via::Kubectl, window, cx)),
            ))
            .child(link("fw-add-ssh", "+ ssh".into(), cx).on_click(
                cx.listener(|this, _, window, cx| this.add_forward(Via::Ssh, window, cx)),
            ));
    let theme = cx.theme();
    v_flex()
        .size_full()
        .bg(theme.sidebar)
        .text_xs()
        .font_family(theme.mono_font_family.clone())
        .child(header)
        .child(body)
        .child(add)
        .child(
            div()
                .flex_none()
                .px_3()
                .pb_2()
                .text_color(faint)
                .child(t!("this machine only · they stop when Yuki quits").into_owned()),
        )
}

/// Faint text that lights up on hover; the caller adds the click.
fn link(id: &'static str, text: String, cx: &App) -> Stateful<Div> {
    let fg = cx.theme().foreground;
    div()
        .id(id)
        .flex_none()
        .cursor_pointer()
        .text_color(ui::faint(cx))
        .hover(move |s| s.text_color(fg))
        .child(text)
}

fn row(
    ix: usize,
    def: &PortForward,
    state: Option<&State>,
    open: bool,
    ws: &str,
    cx: &mut Context<Yuki>,
) -> AnyElement {
    let (mark, mark_color) = glyph(state, cx);
    let theme = cx.theme();
    let (fg, muted, yellow, red, hover, lit, radius) = (
        theme.foreground,
        theme.muted_foreground,
        theme.yellow,
        theme.red,
        theme.list_hover,
        theme.list_active,
        theme.radius,
    );
    let faint = ui::faint(cx);
    let title = match (def.name.is_empty(), def.complete()) {
        (false, _) => def.name.clone(),
        (true, true) => def.remote(),
        (true, false) => t!("new forward").into_owned(),
    };
    let to = match (def.via, def.context.is_empty()) {
        (Via::Kubectl, false) => format!("{} · {}", def.remote(), def.context),
        _ => def.remote(),
    };
    // Second line: where it leads, or what went wrong (full text on hover).
    let (detail, color, full) = match state {
        Some(State::Starting) => (t!("connecting…").into_owned(), muted, None),
        Some(State::Retrying(msg)) => (
            t!("reconnecting · %{why}", why = last_line(msg)).into_owned(),
            yellow,
            Some(msg.clone()),
        ),
        Some(State::Failed(msg)) => (last_line(msg), red, Some(msg.clone())),
        Some(State::Busy(owner)) => (
            t!("port in use by %{owner}", owner = owner).into_owned(),
            yellow,
            None,
        ),
        Some(State::Up) => (to, muted, None),
        // Nothing to start yet: no half-built target (`:0`) on display.
        None if !def.complete() => (t!("incomplete").into_owned(), faint, None),
        None => (to, faint, None),
    };
    let port = match def.local_port {
        0 => ":—".to_string(),
        p => format!(":{p}"),
    };
    let toggle = if !def.complete() {
        // Keeps the port column where the other rows have it.
        div().w(px(20.)).flex_none().into_any_element()
    } else {
        let on = state.is_some();
        let (glyph, tip) = match on {
            true => ("■", t!("stop")),
            false => ("▸", t!("start")),
        };
        let tip = SharedString::from(tip.into_owned());
        let (ws, def) = (ws.to_string(), def.clone());
        div()
            // Its own id per state: a tooltip shown before the click would
            // keep saying the old action.
            .id((if on { "fw-stop" } else { "fw-start" }, ix))
            .flex_none()
            .w(px(20.))
            .h(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius)
            .cursor_pointer()
            .text_color(if on { fg } else { muted })
            .text_sm()
            .hover(|s| s.bg(lit).text_color(fg))
            .child(glyph)
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(move |_, _, cx| {
                forwards::entity(cx).update(cx, |f, cx| match on {
                    true => f.stop(def.local_port, cx),
                    false => f.start(&ws, &def, cx),
                })
            })
            .into_any_element()
    };
    let detail = div()
        .id(("fw-detail", ix))
        .min_w_0()
        .truncate()
        .text_color(color)
        .child(detail)
        .when_some(full, |d, full| {
            let full = SharedString::from(full);
            d.tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
        });
    // The toggle sits beside the clickable part, not inside it: nested, a
    // toggle click also opened the editor.
    h_flex()
        .px_3()
        .gap_2()
        .items_start()
        .when(open, |d| d.bg(lit))
        .hover(move |s| s.bg(hover))
        .child(
            h_flex()
                .id(("fw-row", ix))
                .flex_1()
                .min_w_0()
                .py_1p5()
                .gap_2()
                .items_start()
                .cursor_pointer()
                .on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.edit_forward(ix, false, window, cx)
                    }),
                )
                .child(
                    div()
                        .w(px(12.))
                        .flex_none()
                        .text_color(mark_color)
                        .child(mark),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_color(fg)
                                        .child(title),
                                )
                                .child(div().flex_none().text_color(fg).child(port)),
                        )
                        .child(
                            h_flex()
                                .gap_1p5()
                                .when(def.prod(), |d| {
                                    d.child(div().flex_none().text_color(yellow).child("⚠ prod"))
                                })
                                .child(detail),
                        ),
                ),
        )
        .child(div().pt_1().child(toggle))
        .into_any_element()
}

/// The open forward's fields, label column then input; ports side by side.
fn editor(yuki: &Yuki, ix: usize, cx: &mut Context<Yuki>) -> AnyElement {
    let Some(ed) = yuki.forward_edit.as_ref() else {
        return div().into_any_element();
    };
    let input = |f: Field| {
        ed.inputs
            .iter()
            .find(|(g, _)| *g == f)
            .map(|(_, i)| i.clone())
    };
    let faint = ui::faint(cx);
    let (fg, red, border) = {
        let t = cx.theme();
        (t.foreground, t.red, t.border)
    };
    let label_col = |text: String| div().w(px(72.)).flex_none().text_color(faint).child(text);
    let mut col = v_flex()
        .pl(px(32.))
        .pr_3()
        .py_2()
        .gap_1p5()
        .border_b_1()
        .border_color(border);
    for &f in ed.fields {
        let control = match (f, &ed.context, input(f)) {
            (Field::LocalPort | Field::RemotePort, ..) => continue,
            (Field::Context, Some(select), _) => Select::new(select).xsmall().into_any_element(),
            (_, _, Some(state)) => Input::new(&state).xsmall().into_any_element(),
            _ => continue,
        };
        col = col.child(
            h_flex()
                .gap_2()
                .child(label_col(label(f)))
                .child(div().flex_1().min_w_0().child(control)),
        );
    }
    if let (Some(local), Some(remote)) = (input(Field::LocalPort), input(Field::RemotePort)) {
        col = col.child(
            h_flex()
                .gap_2()
                .child(label_col(t!("ports").into_owned()))
                .child(div().w(px(64.)).child(Input::new(&local).xsmall()))
                .child(div().text_color(faint).child("→"))
                .child(div().w(px(64.)).child(Input::new(&remote).xsmall())),
        );
    }
    col.child(
        h_flex()
            .pt_1()
            .gap_4()
            .child(
                div()
                    .id("fw-remove")
                    .cursor_pointer()
                    .text_color(faint)
                    .hover(move |s| s.text_color(red))
                    .child(t!("remove").into_owned())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.confirm_remove_forward(ix, window, cx)
                    })),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("fw-done")
                    .cursor_pointer()
                    .text_color(faint)
                    .hover(move |s| s.text_color(fg))
                    .child(t!("done").into_owned())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.forward_edit = None;
                        cx.notify();
                    })),
            ),
    )
    .into_any_element()
}
