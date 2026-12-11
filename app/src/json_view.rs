//! Two views of a JSON response: its first list of objects as a table
//! (preview tab) and JSON kept inside string fields expanded into objects
//! (a body-tab toggle; view only — capture still reads the body as received).

use gpui_kit::component::{tooltip::Tooltip, ActiveTheme as _};
use gpui_kit::*;
use serde_json::Value;

use crate::{editor::RequestEditor, table_view::Table};

/// The shallowest non-empty array of objects (`items`, `data`, the root…),
/// one column per key in first-seen order. A missing key is an empty cell;
/// nested values show as compact JSON. A column is numeric when every value
/// in it (nulls aside) is a JSON number — `"9000"` is a string, an id.
pub fn table(v: &Value, max: usize) -> Option<Table> {
    let items = first_list(v)?;
    let shown = &items[..items.len().min(max.saturating_sub(1))];
    let mut cols: Vec<&str> = vec![];
    for o in shown.iter().filter_map(Value::as_object) {
        for k in o.keys() {
            if !cols.contains(&k.as_str()) {
                cols.push(k);
            }
        }
    }
    // JSON kept in a string reads decoded (`"{\"a\":1}"` → `{"a":1}`).
    let cell = |v: &Value| match v {
        Value::String(s) => nested(s, 3).map_or_else(|| s.clone(), |v| v.to_string()),
        v => v.to_string(),
    };
    let mut rows = vec![cols.iter().map(|c| c.to_string()).collect::<Vec<_>>()];
    rows.extend(shown.iter().map(|o| {
        cols.iter()
            .map(|c| o.get(c).map(cell).unwrap_or_default())
            .collect()
    }));
    let numbers = cols
        .iter()
        .map(|c| {
            let mut values = shown
                .iter()
                .filter_map(|o| o.get(c))
                .filter(|v| !v.is_null())
                .peekable();
            values.peek().is_some() && values.all(Value::is_number)
        })
        .collect();
    Some(Table {
        rows,
        hidden: items.len() - shown.len(),
        numbers,
    })
}

/// Breadth-first, so a top-level `items` wins over a list nested in a field.
fn first_list(v: &Value) -> Option<&Vec<Value>> {
    let mut level = vec![v];
    while !level.is_empty() {
        let mut next = vec![];
        for v in level {
            match v {
                Value::Array(a) if !a.is_empty() && a.iter().all(Value::is_object) => {
                    return Some(a)
                }
                Value::Array(a) => next.extend(a),
                Value::Object(o) => next.extend(o.values()),
                _ => {}
            }
        }
        level = next;
    }
    None
}

/// A string holding an object or array, maybe encoded more than once
/// (`"\"{\\\"a\\\":1}\""`). Plain text, numbers in quotes etc. stay strings.
pub fn nested(s: &str, depth: u8) -> Option<Value> {
    let s = s.trim();
    if depth == 0 || !s.starts_with(['{', '[', '"']) {
        return None;
    }
    match serde_json::from_str(s).ok()? {
        Value::String(inner) => nested(&inner, depth - 1),
        v @ (Value::Object(_) | Value::Array(_)) => Some(v),
        _ => None,
    }
}

pub fn has_nested(v: &Value) -> bool {
    match v {
        Value::String(s) => nested(s, 3).is_some(),
        Value::Array(a) => a.iter().any(has_nested),
        Value::Object(o) => o.values().any(has_nested),
        _ => false,
    }
}

/// Replaces every string holding JSON with the value it holds.
pub fn expand(v: &mut Value) {
    match v {
        Value::String(s) => {
            if let Some(mut inner) = nested(s, 3) {
                expand(&mut inner);
                *v = inner;
            }
        }
        Value::Array(a) => a.iter_mut().for_each(expand),
        Value::Object(o) => o.values_mut().for_each(expand),
        _ => {}
    }
}

impl RequestEditor {
    pub(crate) fn toggle_nested(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.expand_nested = !self.expand_nested;
        if let Some(Ok(resp)) = &self.response {
            let (text, _) = crate::response::body_for_editor(resp, self.expand_nested);
            self.response_body
                .update(cx, |s, cx| s.set_value(text, window, cx));
        }
        self.caret = None;
        self.caret_at = None;
        cx.notify();
    }
}

/// The body-tab toggle, shown only when some string field holds JSON.
pub fn toggle(editor: &RequestEditor, cx: &mut Context<RequestEditor>) -> impl IntoElement {
    let fg = cx.theme().foreground;
    div()
        .id("resp-nested")
        .px_1p5()
        .cursor_pointer()
        .hover(move |s| s.text_color(fg))
        .child(if editor.expand_nested {
            t!("collapse strings")
        } else {
            t!("expand strings")
        })
        .tooltip(|window, cx| {
            Tooltip::new(
                t!("show JSON kept inside text fields as objects — view only").into_owned(),
            )
            .build(window, cx)
        })
        .on_click(cx.listener(|this, _, window, cx| this.toggle_nested(window, cx)))
}

#[cfg(test)]
mod tests {
    use super::{expand, has_nested, table};
    use serde_json::json;

    #[test]
    fn table_takes_the_shallowest_list_and_keeps_key_order() {
        let v = json!({
            "meta": {"tags": [{"t": 1}]},
            "items": [{"b": "x", "a": 1}, {"a": 2, "c": null, "d": {"e": [1]}}],
            "page": 1
        });
        let t = table(&v, 1000).unwrap();
        assert_eq!(t.rows[0], ["b", "a", "c", "d"]);
        assert_eq!(t.rows[1], ["x", "1", "", ""]);
        assert_eq!(t.rows[2], ["", "2", "null", r#"{"e":[1]}"#]);
        assert_eq!(t.hidden, 0);
        // Only `a` holds JSON numbers alone; "9" is a string (an id, not a count).
        assert_eq!(t.numbers, [false, true, false, false]);
        let t = table(&json!([{"id": "9", "n": null}, {"n": 2}]), 10).unwrap();
        assert_eq!(t.numbers, [false, true]);
        let t = table(&json!([{"p": "\"{\\\"a\\\":1}\""}]), 10).unwrap();
        assert_eq!(t.rows[1], [r#"{"a":1}"#]);
        // max counts the header: 2 lines = 1 item, 1 left out.
        let t = table(&v, 2).unwrap();
        assert_eq!((t.rows.len(), t.hidden), (2, 1));
        assert!(table(&json!({"a": [1, 2], "b": {"c": 1}}), 10).is_none());
    }

    #[test]
    fn expands_json_strings_even_double_encoded() {
        let mut v = json!({
            "twice": "\"{\\\"PaymentId\\\":\\\"5d5a\\\",\\\"inner\\\":\\\"[1]\\\"}\"",
            "once": "[{\"a\":1}]",
            "number": "12",
            "text": "{not json",
            "quoted": "\"hello\""
        });
        assert!(has_nested(&v));
        expand(&mut v);
        assert_eq!(v["twice"], json!({"PaymentId": "5d5a", "inner": [1]}));
        assert_eq!(v["once"], json!([{"a": 1}]));
        assert_eq!(v["number"], "12");
        assert_eq!(v["text"], "{not json");
        assert_eq!(v["quoted"], "\"hello\"");
        assert!(!has_nested(&json!({"a": "x", "b": [1, "2"]})));
    }
}
