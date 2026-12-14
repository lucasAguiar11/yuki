//! The JSON preview table's toolbar: a row filter and the API's pages.
//! A page move writes the request's `page` query row, like an edit, and sends.

use gpui_kit::component::{h_flex, input::Input, v_flex, ActiveTheme as _, Sizable as _};
use gpui_kit::{prelude::FluentBuilder as _, *};
use serde_json::Value;

use crate::editor::RequestEditor;

/// ponytail: only `page=N` paging (1-based); offset/cursor APIs get no pager.
pub const PAGE: &str = "page";

/// Names APIs give the current page: in a response, or as the query parameter.
const CURRENT: [&str; 5] = [
    "page",
    "currentPage",
    "current_page",
    "pageNumber",
    "page_number",
];
const COUNT: [&str; 6] = [
    "totalPages",
    "total_pages",
    "pageCount",
    "page_count",
    "lastPage",
    "last_page",
];
const ITEMS: [&str; 6] = [
    "totalItems",
    "total_items",
    "totalCount",
    "total_count",
    "totalElements",
    "total",
];
const SIZE: [&str; 6] = [
    "limit",
    "pageSize",
    "page_size",
    "perPage",
    "per_page",
    "size",
];

/// What a JSON body says about its pages.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pages {
    pub total: Option<u64>,
    pub current: Option<u64>,
}

fn num(o: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter().find_map(|k| o.get(k)?.as_u64())
}

/// The count at `total_path` (dotted, `pagination.totalPages`) when set, else
/// presumed: the body or one object down with a page count, total items and a
/// page size, or a current page.
pub fn pages(v: &Value, total_path: Option<&str>) -> Pages {
    let ratio = |o: &Value| match (num(o, &ITEMS), num(o, &SIZE)) {
        (Some(items), Some(size)) if size > 0 => Some(items.div_ceil(size)),
        _ => None,
    };
    let count = |o: &Value| num(o, &COUNT).or_else(|| ratio(o));
    let holder = v.as_object().and_then(|o| {
        std::iter::once(v)
            .chain(o.values())
            .find(|o| count(o).is_some() || num(o, &CURRENT).is_some())
    });
    let total = match total_path {
        Some(path) => {
            let path = path.trim_start_matches("$.").replace('.', "/");
            v.pointer(&format!("/{path}")).and_then(Value::as_u64)
        }
        None => holder.and_then(count),
    };
    Pages {
        total,
        current: holder.and_then(|o| num(o, &CURRENT)),
    }
}

/// The query parameter to page with: the configured one, else a page-like
/// one the request already sends, else `page`.
pub fn page_param(configured: Option<&str>, url: &str) -> String {
    configured
        .or_else(|| CURRENT.into_iter().find(|n| query_u64(url, n).is_some()))
        .unwrap_or(PAGE)
        .to_string()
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

/// `‹ page 2 / 7129 ›`, when the request or the body says it pages (no page
/// query sent: the body's current page, else 1).
fn pager(editor: &RequestEditor, cx: &mut Context<RequestEditor>) -> Option<AnyElement> {
    let url = &editor.sent.as_ref()?.url;
    let param = page_param(editor.paging(cx).param.as_deref(), url);
    let Pages { total, current } = editor.pages;
    let page = query_u64(url, &param).or(current).or(total.map(|_| 1))?;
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
        let param = param.clone();
        div()
            .id(id)
            .px_2()
            .rounded(radius)
            .text_color(if to.is_some() { fg } else { faint })
            .when_some(to, |d, to| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.query.set_pair(&param, &to.to_string(), window, cx);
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
    use super::{matches, page_param, pages, query_u64, Pages};
    use serde_json::json;

    #[test]
    fn reads_the_page_query() {
        let url = "https://h:8083/api/tx?initialDate=2026-11-01T00%3A00%3A00.000Z&page=1&limit=100";
        assert_eq!(query_u64(url, "page"), Some(1));
        // `pageSize` isn't `page`.
        assert_eq!(query_u64("http://h/x?pageSize=5", "page"), None);
    }

    #[test]
    fn presumes_the_pages_from_the_body() {
        let total = |v: serde_json::Value, path: Option<&str>| pages(&v, path).total;
        assert_eq!(
            total(json!({"items": [], "totalPages": 7129}), None),
            Some(7129)
        );
        assert_eq!(total(json!({"last_page": 3}), None), Some(3));
        // One object down (`pagination`, `meta`), never inside the rows or deeper.
        let body =
            json!({"items": [{"pageCount": 9}], "pagination": {"page": 2, "totalPages": 2190}});
        assert_eq!(
            pages(&body, None),
            Pages {
                total: Some(2190),
                current: Some(2)
            }
        );
        assert_eq!(total(json!({"a": {"b": {"totalPages": 3}}}), None), None);
        // Items over page size, rounded up; a zero size is no count.
        assert_eq!(
            total(json!({"meta": {"total": 21894, "per_page": 10}}), None),
            Some(2190)
        );
        assert_eq!(total(json!({"total": 5, "limit": 0}), None), None);
        // A current page alone still says it pages.
        assert_eq!(
            pages(&json!({"page": 1, "data": []}), None).current,
            Some(1)
        );
        // A configured path wins and is the only place the count is read.
        let body = json!({"totalPages": 1, "x": {"pages": 4}});
        assert_eq!(total(body.clone(), Some("x.pages")), Some(4));
        assert_eq!(total(body.clone(), Some("$.x.pages")), Some(4));
        assert_eq!(total(body, Some("x.nope")), None);
    }

    #[test]
    fn presumes_the_page_param_from_the_url() {
        assert_eq!(page_param(Some("p"), "http://h/x?page=2"), "p");
        assert_eq!(
            page_param(None, "http://h/x?size=5&pageNumber=2"),
            "pageNumber"
        );
        assert_eq!(page_param(None, "http://h/x?pageSize=5"), "page");
    }

    #[test]
    fn marks_every_match_ignoring_case() {
        assert_eq!(matches("Pix e PIX", "pix"), [0..3, 6..9]);
        assert!(matches("visa", "").is_empty());
        assert!(matches("visa", "pix").is_empty());
    }
}
