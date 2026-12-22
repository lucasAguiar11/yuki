use gpui_kit::base::text::TextView;
use gpui_kit::component::{
    h_flex,
    input::{Copy, Editor, SelectAll},
    tooltip::Tooltip,
    v_flex, ActiveTheme as _, Icon, Sizable as _,
};
use gpui_kit::{prelude::FluentBuilder as _, *};
use yuki_core::HttpResponse;

use crate::{
    editor::{RequestEditor, RespTab},
    sent, ui, CaptureField, CopyForLlm, CopySelector,
};

/// Body text for the read-only viewer + highlighter language; `expand`
/// opens JSON kept inside string fields (`json_view::expand`).
pub fn body_for_editor(resp: &HttpResponse, expand: bool) -> (String, &'static str) {
    if !resp.sse_frames.is_empty() {
        let frames = resp
            .sse_frames
            .iter()
            .map(|f| format!("[{}] {}", f.event.as_deref().unwrap_or("message"), f.data));
        return (frames.collect::<Vec<_>>().join("\n"), "text");
    }
    if !resp.body_is_text {
        return (
            t!("<binary, %{size}>", size = ui::human_bytes(resp.body_size)).into_owned(),
            "text",
        );
    }
    if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&resp.body) {
        if expand {
            crate::json_view::expand(&mut v);
        }
        let pretty = serde_json::to_string_pretty(&v).unwrap_or_else(|_| resp.body.clone());
        return (pretty, "json");
    }
    // XML rides the HTML grammar (same tags/attributes; no XML grammar ships).
    let ct = |s: &str| {
        resp.headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("content-type") && h.value.contains(s))
    };
    if ct("xml") || resp.body.trim_start().starts_with("<?xml") {
        let pretty = crate::xml::pretty_xml(&resp.body, false).unwrap_or_else(|| resp.body.clone());
        return (pretty, "html");
    }
    (resp.body.clone(), if ct("html") { "html" } else { "text" })
}

fn is_csv(resp: &HttpResponse) -> bool {
    resp.body_is_text && crate::csv::is_csv(crate::binary::content_type(resp))
}

/// HTML renders as a page; CSV and a JSON list of objects as a table.
fn has_preview(editor: &RequestEditor, resp: &HttpResponse) -> bool {
    resp.body_is_text && crate::binary::content_type(resp) == "text/html"
        || is_csv(resp)
        || editor.json_table.is_some()
}

/// The tab actually shown: preview falls back to body when there's nothing to preview.
fn shown_tab(editor: &RequestEditor, resp: &HttpResponse) -> RespTab {
    match editor.resp_tab {
        RespTab::Preview if !has_preview(editor, resp) => RespTab::Body,
        t => t,
    }
}

pub fn render(editor: &RequestEditor, cx: &mut Context<RequestEditor>) -> AnyElement {
    if !editor.response_open {
        let beside = cx.global::<crate::prefs::Prefs>().response_beside;
        if beside {
            return rail(editor, cx).into_any_element();
        }
        // Under the editor: the strip alone, status and history still visible.
        return div()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(strip(editor, cx))
            .into_any_element();
    }
    let content = match &editor.response {
        None => empty(editor, cx),
        Some(Err(f)) => crate::send_fail::render(editor, f, cx),
        Some(Ok(resp)) => match shown_tab(editor, resp) {
            RespTab::Body if !resp.body_is_text && resp.sse_frames.is_empty() => {
                crate::binary::render(editor, resp, cx)
            }
            RespTab::Body => {
                div()
                    .size_full()
                    .pl_2()
                    .key_context("ResponseBody")
                    .on_action(cx.listener(|this, _: &CaptureField, window, cx| {
                        this.start_capture(window, cx)
                    }))
                    .on_action(cx.listener(|this, _: &CopySelector, _, cx| this.copy_selector(cx)))
                    .child({
                        // Replaces the read-only default (copy, select all) and adds the
                        // field actions; right-click moves the caret, so they act on the
                        // field under the click.
                        let this = cx.entity().downgrade();
                        Editor::new(&editor.response_body)
                            .appearance(false)
                            .readonly(true)
                            .h_full()
                            .context_menu(move |m, _, cx| {
                                let no_field =
                                    this.upgrade().is_none_or(|e| e.read(cx).caret.is_none());
                                m.menu(t!("copy"), Box::new(Copy))
                                    .menu(t!("select all"), Box::new(SelectAll))
                                    .separator()
                                    .menu_with_disabled(
                                        t!("copy selector"),
                                        no_field,
                                        Box::new(CopySelector),
                                    )
                                    .menu_with_disabled(
                                        t!("→ variable"),
                                        no_field,
                                        Box::new(CaptureField),
                                    )
                            })
                    })
                    .into_any_element()
            }
            RespTab::Preview if is_csv(resp) => crate::csv::render(&resp.body, editor, cx),
            RespTab::Preview if editor.embedded.is_some() => {
                crate::binary::render(editor, resp, cx)
            }
            RespTab::Preview => match &editor.json_table {
                Some(_) => crate::json_table::render(editor, cx),
                None => TextView::html("resp-html", resp.body.clone())
                    .scrollable(true)
                    .selectable(true)
                    .size_full()
                    .px_4()
                    .into_any_element(),
            },
            RespTab::Headers => headers_table(resp, cx),
            // A load run's answer lists its sends; any other, its own events.
            RespTab::Log if !resp.load_log.is_empty() => crate::load_log::render(
                &resp.load_log,
                &editor.log_open,
                editor.sent.as_ref(),
                editor.reveal_tokens,
                &editor.timeline_focus,
                cx,
            ),
            RespTab::Log => sent::render(
                &resp.events,
                editor.sent.as_ref(),
                editor.reveal_tokens,
                &editor.timeline_focus,
                cx,
            ),
        },
    };
    v_flex()
        .size_full()
        // Nothing sent yet: the sleeping cat says it; an empty strip would too.
        .when(
            editor.response.is_some() || editor.sending || !editor.history.is_empty(),
            |r| r.child(strip(editor, cx)),
        )
        .child(div().flex_1().min_h_0().child(content))
        // Under the body: appearing on a click shrinks the editor from the
        // bottom, so the clicked text stays put.
        .when(
            match &editor.response {
                Some(Ok(r)) => shown_tab(editor, r),
                _ => editor.resp_tab,
            } == RespTab::Body,
            |r| r.children(editor.render_capture_bar(cx)),
        )
        .into_any_element()
}

/// Collapsed beside the editor: a column at its right edge with the status
/// code; a click anywhere on it brings the response back.
fn rail(editor: &RequestEditor, cx: &mut Context<RequestEditor>) -> impl IntoElement {
    let theme = cx.theme();
    let fg = theme.foreground;
    let status = match editor.response.as_ref().filter(|_| !editor.sending) {
        Some(Ok(r)) => Some((r.status.to_string(), ui::status_color(r.status, cx))),
        Some(Err(_)) => Some(("✕".into(), theme.red)),
        None => None,
    };
    v_flex()
        .id("response-rail")
        .w(px(32.))
        .h_full()
        .flex_none()
        .items_center()
        .pt_2()
        .gap_2()
        .text_xs()
        .font_family(theme.mono_font_family.clone())
        .text_color(theme.muted_foreground)
        .bg(theme.sidebar)
        .border_l_1()
        .border_color(theme.border)
        .cursor_pointer()
        .hover(move |s| s.text_color(fg))
        .child("◂")
        .children(status.map(|(s, c)| {
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c)
                .child(s)
        }))
        .tooltip(|window, cx| Tooltip::new(t!("response ⌘J").into_owned()).build(window, cx))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_response(cx)))
}

/// `copy all` · `show tokens`, beside the log tab.
fn log_tools(text: String, reveal: bool, cx: &mut Context<RequestEditor>) -> [AnyElement; 2] {
    let fg = cx.theme().foreground;
    [
        div()
            .id("log-copy")
            .px_1p5()
            .cursor_pointer()
            .hover(move |s| s.text_color(fg))
            .child(t!("copy all"))
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
            })
            .into_any_element(),
        div()
            .id("log-reveal")
            .px_1p5()
            .cursor_pointer()
            .hover(move |s| s.text_color(fg))
            .child(if reveal {
                t!("hide tokens")
            } else {
                t!("show tokens")
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.reveal_tokens = !this.reveal_tokens;
                cx.notify();
            }))
            .into_any_element(),
    ]
}

/// `200 OK · 128 ms · 1.0 KB · 14:03:12   body  headers 20  log   ●●●●`
fn strip(editor: &RequestEditor, cx: &mut Context<RequestEditor>) -> impl IntoElement {
    let toggle = cx.listener(|this, _, _, cx| this.toggle_response(cx));
    let theme = cx.theme();
    let (fg, muted) = (theme.foreground, theme.muted_foreground);
    let mut row = h_flex()
        .h(px(30.))
        .px_4()
        .gap_2()
        .text_xs()
        .font_family(theme.mono_font_family.clone())
        .text_color(muted)
        .bg(theme.sidebar)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .id("toggle-response")
                .cursor_pointer()
                .hover(move |s| s.text_color(fg))
                // Beside, it folds to the right edge.
                .child(
                    if editor.response_open && !cx.global::<crate::prefs::Prefs>().response_beside {
                        "▾"
                    } else {
                        "▸"
                    },
                )
                .tooltip(|window, cx| {
                    Tooltip::new(t!("response ⌘J").into_owned()).build(window, cx)
                })
                .on_click(toggle),
        );

    // While a send is in flight the strip shows its clock, not the old result.
    if let Some(Ok(resp)) = editor.response.as_ref().filter(|_| !editor.sending) {
        let tab = |id: &'static str, label: String, t: RespTab, cx: &mut Context<RequestEditor>| {
            let active = shown_tab(editor, resp) == t;
            div()
                .id(id)
                .px_1p5()
                .rounded(cx.theme().radius)
                .cursor_pointer()
                .when(active, |s| {
                    s.bg(cx.theme().secondary).text_color(cx.theme().foreground)
                })
                .hover(|s| s.text_color(cx.theme().foreground))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.resp_tab = t;
                    this.response_open = true;
                    cx.notify();
                }))
        };
        // When it was sent (local time), if history has it.
        let at = editor
            .history
            .iter()
            .find(|s| s.id == resp.response_id)
            .map(|s| ui::clock(&s.recorded_at));
        row = row
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui::status_color(resp.status, cx))
                    .child(format!("{} {}", resp.status, resp.status_text)),
            )
            .child(
                div()
                    .id("resp-time")
                    .child(format!("{:.0} ms", resp.timing.total_ms))
                    .tooltip({
                        let label = SharedString::from(timing_label(resp));
                        move |window, cx| Tooltip::new(label.clone()).build(window, cx)
                    }),
            )
            .child(ui::human_bytes(resp.body_size))
            .when(resp.events.iter().any(|e| e.kind == "tls"), |r| {
                r.child(
                    div()
                        .id("resp-tls")
                        .text_color(cx.theme().warning)
                        .child(t!("⚠ unverified"))
                        .tooltip(|window, cx| {
                            Tooltip::new(t!("the TLS certificate wasn't checked: accepting invalid certificates is on (settings → workspace or general)").into_owned())
                                .build(window, cx)
                        }),
                )
            })
            .children(at.map(|t| div().text_color(ui::faint(cx)).child(t)))
            .child(div().w(px(16.)))
            .child(tab("resp-body", "body".into(), RespTab::Body, cx))
            .when(has_preview(editor, resp), |r| {
                r.child(tab(
                    "resp-preview",
                    t!("preview").into_owned(),
                    RespTab::Preview,
                    cx,
                ))
            })
            .child(tab(
                "resp-headers",
                format!("headers {}", resp.headers.len()),
                RespTab::Headers,
                cx,
            ))
            .child(tab("resp-log", "log".into(), RespTab::Log, cx))
            .when(
                editor.nested_json && shown_tab(editor, resp) == RespTab::Body,
                |r| r.child(crate::json_view::toggle(editor, cx)),
            )
            // Outside the log itself: clicks there start a selection.
            .when(shown_tab(editor, resp) == RespTab::Log, |r| {
                let (sent, reveal) = (editor.sent.as_ref(), editor.reveal_tokens);
                let text = if resp.load_log.is_empty() {
                    sent::copy_text(&resp.events, sent, reveal)
                } else {
                    crate::load_log::copy_text(&resp.load_log, sent, reveal)
                };
                r.children(log_tools(text, editor.reveal_tokens, cx))
            });
    } else if editor.sending {
        row = row.child(t!("sending… %{elapsed}", elapsed = editor.elapsed()).into_owned());
    } else if let Some(Err(f)) = &editor.response {
        let text = sent::copy_text(&f.events, editor.sent.as_ref(), editor.reveal_tokens);
        let theme = cx.theme();
        row = row
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.red)
                    .child(t!("✕ not sent")),
            )
            .child(div().w(px(16.)))
            // A failure's only tab: the panel below is its log.
            .child(
                div()
                    .px_1p5()
                    .rounded(theme.radius)
                    .bg(theme.secondary)
                    .text_color(theme.foreground)
                    .child("log"),
            )
            .children(log_tools(text, editor.reveal_tokens, cx));
    }
    // Any finished response (SSE has its frames, not a body): its file, as sent.
    let download =
        matches!(&editor.response, Some(Ok(r)) if r.sse_frames.is_empty()) && !editor.sending;
    let failed = matches!(editor.response, Some(Err(_))) && !editor.sending;
    let (fg, hover_bg, radius) = (
        cx.theme().foreground,
        cx.theme().list_hover,
        cx.theme().radius,
    );
    row.child(div().flex_1())
        .children(
            editor
                .file_note
                .clone()
                .map(|n| div().max_w(px(360.)).truncate().child(n)),
        )
        .when(download || failed, |r| {
            // Icon-only actions on the response, tooltip names them.
            let icon = |id: &'static str, icon: assets::IconName, tip: &'static str| {
                div()
                    .id(id)
                    .p_0p5()
                    .rounded(radius)
                    .cursor_pointer()
                    .hover(move |s| s.text_color(fg).bg(hover_bg))
                    .child(Icon::new(icon).xsmall())
                    .tooltip(move |window, cx| Tooltip::new(t!(tip).into_owned()).build(window, cx))
            };
            r.child(
                icon("resp-llm", assets::IconName::Bot, "copy for LLM")
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(CopyForLlm), cx)),
            )
            .when(download, |r| {
                r.child(
                    icon("resp-download", assets::IconName::Download, "download…")
                        .on_click(cx.listener(|this, _, _, cx| this.download(cx))),
                )
            })
        })
        .children(crate::history::render(editor, cx))
}

/// `server wait 112 ms · download 16 ms` — the phases the client can measure.
fn timing_label(resp: &HttpResponse) -> String {
    let t = &resp.timing;
    let phases = [
        ("dns", t.dns_ms),
        ("connection", t.connect_ms),
        ("tls", t.tls_ms),
        ("server wait", t.first_byte_ms),
        ("download", t.download_ms),
    ];
    let parts: Vec<String> = phases
        .iter()
        .filter(|(_, ms)| *ms >= 0.5)
        .map(|(name, ms)| format!("{} {ms:.0} ms", t!(*name)))
        .collect();
    if parts.is_empty() {
        t!("no timing breakdown").into_owned()
    } else {
        parts.join(" · ")
    }
}

fn headers_table(resp: &HttpResponse, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .id("resp-headers-table")
        .size_full()
        .overflow_y_scroll()
        .px_4()
        .py_2()
        .text_sm()
        .children(resp.headers.iter().map(|h| {
            h_flex()
                .gap_4()
                .py_0p5()
                .items_start()
                .child(
                    div()
                        .w(px(220.))
                        .flex_none()
                        .text_color(theme.muted_foreground)
                        .child(h.name.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .text_color(theme.foreground)
                        .child(h.value.clone()),
                )
        }))
        .into_any_element()
}

fn empty(editor: &RequestEditor, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (title, hint) = if editor.sending {
        (
            t!("sending… %{elapsed}", elapsed = editor.elapsed()).into_owned(),
            t!("⌘↵ cancels"),
        )
    } else {
        (
            t!("no response yet").into_owned(),
            t!("⌘↵ sends the request"),
        )
    };
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_1()
        .text_sm()
        // Intrinsic size 48 in sleep.svg: gpui rasterizes SVGs at ×2 of it.
        .when(!editor.sending, |s| {
            s.child(
                img(crate::ui::themed_svg("sleep.svg", cx))
                    .size(px(48.))
                    .mb_2(),
            )
        })
        .child(div().text_color(theme.foreground).child(title))
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(hint),
        )
        .into_any_element()
}
