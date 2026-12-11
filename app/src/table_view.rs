//! The preview table (CSV, and a JSON list of objects via `json_table`):
//! monospace, header fixed on top, always-on scrollbars; a clicked cell
//! shows in full below it.

use gpui_kit::base::SelectableText;
use gpui_kit::component::{
    h_flex,
    scroll::{Scrollbar, ScrollbarMode},
    v_flex, ActiveTheme as _,
};
use gpui_kit::{prelude::FluentBuilder as _, *};

use crate::editor::RequestEditor;

/// Column width cap, in characters; longer cells truncate.
const MAX_CHARS: usize = 40;

/// What the preview table draws: `rows[0]` is the header, `hidden` more rows
/// were left out, and `numbers[c]` says column `c` holds numbers (right-aligned,
/// in the syntax number color the body tab uses).
pub struct Table {
    pub rows: Vec<Vec<String>>,
    pub hidden: usize,
    pub numbers: Vec<bool>,
}

/// Columns are sized from every row, so a filter doesn't make them jump;
/// `shown` are the body rows drawn, each with its index in `table.rows`, which
/// a clicked cell keeps (`table_cell`). `query` (lowercase) is marked in them.
pub fn render_rows(
    table: &Table,
    shown: &[(usize, &Vec<String>)],
    query: &str,
    editor: &RequestEditor,
    cx: &mut Context<RequestEditor>,
) -> AnyElement {
    let (all, hidden, numbers) = (&table.rows, table.hidden, &table.numbers);
    let picked = editor.table_cell;
    let (border, header_bg, fg, pick_bg, hover_bg, muted, mono, mark_bg, number) = {
        let t = cx.theme();
        let number = t
            .highlight_theme
            .style
            .syntax
            .style("number")
            .and_then(|s| s.color)
            .unwrap_or(t.foreground);
        (
            t.border,
            t.sidebar,
            t.foreground,
            t.secondary,
            t.list_hover,
            t.muted_foreground,
            t.mono_font_family.clone(),
            t.yellow.opacity(0.3),
            number,
        )
    };
    let mark = HighlightStyle {
        color: Some(fg),
        background_color: Some(mark_bg),
        ..Default::default()
    };
    let faint = crate::ui::faint(cx);
    let cols = all.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..cols)
        .map(|c| {
            all.iter()
                .filter_map(|r| r.get(c))
                .map(|s| s.chars().count())
                .max()
                .unwrap_or(0)
                .clamp(3, MAX_CHARS)
        })
        .collect();
    let is_number = |c: usize| numbers.get(c).copied().unwrap_or(false);
    // Mono advance ≈ 0.6em at the table's 12px, plus the cell padding.
    let width = |chars: usize| px(chars as f32 * 7.2 + 16.);
    // Its real width: the scroll area sizes to it, so wide tables scroll sideways.
    let total: f32 = widths.iter().map(|w| f32::from(width(*w))).sum();
    let cell = |c: usize| {
        div()
            .w(width(widths[c]))
            .flex_none()
            .px_2()
            .py_0p5()
            .truncate()
            .when(is_number(c), |d| d.text_right())
    };
    let scroll = &editor.table_scroll;
    // Outside the scroll area so it stays while rows scroll up; it follows the
    // sideways scroll by hand (scrolling re-renders the editor).
    let header = h_flex()
        .w(px(total))
        .flex_none()
        .ml(scroll.offset().x)
        .bg(header_bg)
        .text_color(fg)
        .font_weight(FontWeight::SEMIBOLD)
        .border_b_1()
        .border_color(border)
        .children((0..cols).map(|c| cell(c).child(all[0].get(c).cloned().unwrap_or_default())));
    let mut body = v_flex().w(px(total));
    for &(r, row) in shown {
        let cells = (0..cols).map(|c| {
            let text = row.get(c).cloned().unwrap_or_default();
            let null = text == "null";
            let marks = crate::json_table::matches(&text, query)
                .into_iter()
                .map(|r| (r, mark));
            cell(c)
                .id(("cell", r * cols + c))
                .cursor_pointer()
                .when(null, |d| d.text_color(faint))
                .when(is_number(c) && !null, |d| d.text_color(number))
                .map(|d| {
                    if picked == Some((r, c)) {
                        d.bg(pick_bg).text_color(fg)
                    } else {
                        d.hover(move |s| s.bg(hover_bg))
                    }
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.table_cell = Some((r, c));
                    cx.notify();
                }))
                .child(StyledText::new(text).with_highlights(marks.collect::<Vec<_>>()))
        });
        body = body.child(
            h_flex()
                .border_b_1()
                .border_color(border)
                .children(cells.collect::<Vec<_>>()),
        );
    }
    let area =
        div()
            .id("csv-preview")
            .size_full()
            .track_scroll(scroll)
            .overflow_scroll()
            .px_2()
            .pb_2()
            .child(body)
            .when(hidden > 0, |s| {
                s.child(div().p_2().child(
                    t!("%{n} more rows — save the file to see them", n = hidden).into_owned(),
                ))
            });
    let detail = picked.and_then(|(r, c)| {
        let name = all[0].get(c).cloned().unwrap_or_default();
        Some(detail(&name, r, all.get(r)?.get(c)?, cx))
    });
    v_flex()
        .size_full()
        .text_xs()
        .font_family(mono)
        .text_color(muted)
        .child(
            div()
                .flex_none()
                .overflow_hidden()
                .px_2()
                .pt_2()
                .child(header),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .relative()
                .child(area)
                // Bars always shown: the theme's fade-in-on-scroll hides that a
                // wide table scrolls sideways, and without a trackpad it's unreachable.
                .child(
                    div().absolute().inset_0().child(
                        Scrollbar::new(scroll)
                            .mode(ScrollbarMode::Always)
                            .viewport_from_layout(),
                    ),
                ),
        )
        .children(detail)
        .into_any_element()
}

/// The clicked cell in full, selectable (JSON, even kept in a string, pretty).
fn detail(name: &str, row: usize, value: &str, cx: &mut Context<RequestEditor>) -> AnyElement {
    let text = crate::json_view::nested(value, 3)
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .unwrap_or_else(|| value.to_string());
    let close = cx.listener(|this, _, _, cx| {
        this.table_cell = None;
        cx.notify();
    });
    let (border, fg, hover_bg, radius) = {
        let t = cx.theme();
        (t.border, t.foreground, t.list_hover, t.radius)
    };
    let faint = crate::ui::faint(cx);
    let action = move |id: &'static str| {
        div()
            .id(id)
            .px_1()
            .rounded(radius)
            .cursor_pointer()
            .hover(move |s| s.text_color(fg).bg(hover_bg))
    };
    let copy = text.clone();
    v_flex()
        .flex_none()
        .max_h(px(200.))
        .border_t_1()
        .border_color(border)
        .px_3()
        .py_2()
        .gap_1()
        .child(
            h_flex()
                .gap_3()
                .text_color(faint)
                .child(t!("%{col} · row %{n}", col = name, n = row).into_owned())
                .child(div().flex_1())
                .child(
                    action("cell-copy")
                        .child(t!("copy"))
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                        }),
                )
                .child(action("cell-close").child("✕").on_click(close)),
        )
        .child(
            div()
                .id("cell-value")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .text_color(fg)
                // Dragging a selection repaints as it moves (`inbox_detail`).
                .on_mouse_move(|e, window, _| {
                    if e.dragging() {
                        window.refresh()
                    }
                })
                .children(text.lines().enumerate().map(|(i, l)| {
                    SelectableText::new(("cell-line", i), l.to_string()).document_order(i as u64)
                })),
        )
        .into_any_element()
}
