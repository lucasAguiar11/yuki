//! The JSON preview table's toolbar: a row filter and the API's pages.
//! A page move writes the request's `page` query row, like an edit, and sends.

use gpui_kit::component::{h_flex, input::Input, v_flex, ActiveTheme as _, Sizable as _};
use gpui_kit::{prelude::FluentBuilder as _, *};
use serde_json::Value;

use crate::editor::RequestEditor;

/// ponytail: only `page=N` paging; offset/cursor APIs get no pager.
const PAGE: &str = "page";

/// Top-level page count, under the names APIs commonly use.
pub fn total_pages(v: &Value) -> Option<u64> {
    [
        "totalPages",
        "total_pages",
        "pageCount",
        "page_count",
        "lastPage",
        "last_page",
    ]
    .iter()
    .find_map(|k| v.get(k)?.as_u64())
}

/// The `name` query parameter of `url` as a number.
pub fn query_u64(url: &str, name: &str) -> Option<u64> {
    let query = url.split('#').next()?.split_once('?')?.1;
    query
        .split('&')
        .find_map(|p| p.strip_prefix(name)?.strip_prefix('='))
        .and_then(|v| v.parse().ok())
}

pub fn render(editor: &RequestEditor, cx: &mut Context<RequestEditor>) -> AnyElement {
    let Some(table) = &editor.json_table else {
        return div().into_any_element();
    };
    let query = editor.table_filter.read(cx).value().trim().to_lowercase();
    let rows = &table.rows;
    let items = rows.len() - 1;
    // ponytail: lowercases every cell per render; fine for a page of rows.
    let shown: Vec<(usize, &Vec<String>)> = rows
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, r)| query.is_empty() || r.iter().any(|c| c.to_lowercase().contains(&query)))
        .collect();
    let pager = pager(editor, cx);
    let muted = cx.theme().muted_foreground;
    v_flex()
        .size_full()
        .child(
            h_flex()
                .px_2()
                .pt_2()
                .gap_3()
                .text_xs()
                .text_color(muted)
                .child(
                    div()
                        .w(px(280.))
                        .child(Input::new(&editor.table_filter).small()),
                )
                .child(if query.is_empty() {
                    t!("%{n} rows", n = items).into_owned()
                } else {
                    t!("%{n} of %{total} rows", n = shown.len(), total = items).into_owned()
                })
                .child(div().flex_1())
                .children(pager),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .child(crate::table_view::render_rows(
                    table, &shown, &query, editor, cx,
                )),
        )
        .into_any_element()
}

/// `‹ page 2 / 7129 ›`, when the request went out with a `page` query.
fn pager(editor: &RequestEditor, cx: &mut Context<RequestEditor>) -> Option<AnyElement> {
    let page = query_u64(&editor.sent.as_ref()?.url, PAGE)?;
    let total = editor.total_pages;
    let idle = !editor.sending;
    let (fg, hover_bg, radius) = {
        let t = cx.theme();
        (t.foreground, t.list_hover, t.radius)
    };
    let faint = crate::ui::faint(cx);
    let step = |id: &'static str,
                label: &'static str,
                to: Option<u64>,
                cx: &mut Context<RequestEditor>| {
        let to = to.filter(|_| idle);
        div()
            .id(id)
            .px_2()
            .rounded(radius)
            .text_color(if to.is_some() { fg } else { faint })
            .when_some(to, |d, to| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.query.set_pair(PAGE, &to.to_string(), window, cx);
                        this.refresh_dirty(cx);
                        let env = this.env_id.clone();
                        this.send(env, window, cx)
                    }))
            })
            .child(label)
    };
    let prev = step("page-prev", "‹", (page > 1).then(|| page - 1), cx);
    let next = step(
        "page-next",
        "›",
        total.is_none_or(|t| page < t).then_some(page + 1),
        cx,
    );
    let label = match total {
        Some(t) => t!("page %{n} / %{total}", n = page, total = t),
        None => t!("page %{n}", n = page),
    };
    Some(
        h_flex()
            .font_family(cx.theme().mono_font_family.clone())
            .child(prev)
            .child(label.into_owned())
            .child(next)
            .into_any_element(),
    )
}

/// Where `query` (already lowercase) occurs in `text`, ignoring case.
/// ponytail: none when lowercasing changes the byte length (rare non-ASCII).
pub fn matches(text: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    let lower = text.to_lowercase();
    if query.is_empty() || lower.len() != text.len() {
        return vec![];
    }
    lower
        .match_indices(query)
        .map(|(i, m)| i..i + m.len())
        .filter(|r| text.is_char_boundary(r.start) && text.is_char_boundary(r.end))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{matches, query_u64, total_pages};
    use serde_json::json;

    #[test]
    fn reads_the_page_query() {
        let url = "https://h:8083/api/tx?initialDate=2026-11-01T00%3A00%3A00.000Z&page=1&limit=100";
        assert_eq!(query_u64(url, "page"), Some(1));
        // `pageSize` isn't `page`.
        assert_eq!(query_u64("http://h/x?pageSize=5", "page"), None);
    }

    #[test]
    fn reads_the_page_count() {
        assert_eq!(
            total_pages(&json!({"items": [], "totalPages": 7129})),
            Some(7129)
        );
        assert_eq!(total_pages(&json!({"last_page": 3})), Some(3));
        assert_eq!(total_pages(&json!({"meta": {"totalPages": 3}})), None);
    }

    #[test]
    fn marks_every_match_ignoring_case() {
        assert_eq!(matches("Pix e PIX", "pix"), [0..3, 6..9]);
        assert!(matches("visa", "").is_empty());
        assert!(matches("visa", "pix").is_empty());
    }
}
