//! yuki: `{{ … }}` templates aren't the body language's syntax. A bare one
//! (`"id": {{ID}},`) is a JSON parse error that turns every later key into a
//! string, so the parser gets a copy with each template swapped for a
//! same-length number (`1000…`): a valid value in JSON/GraphQL, inert inside
//! strings. Same length and no newlines, so offsets and styles still line up.

use ropey::Rope;

use super::{InputEdit, Point, RopeExt as _};

/// `text` with its one-line templates masked; `None` when it has none.
pub(crate) fn mask(text: &Rope) -> Option<Rope> {
    let mut s = text.to_string();
    let mut from = 0;
    let mut masked = false;
    while let Some(open) = s[from..].find("{{") {
        let start = from + open;
        let line_end = s[start..].find('\n').map_or(s.len(), |i| start + i);
        let Some(close) = s[start + 2..line_end].find("}}") else {
            from = start + 2;
            continue;
        };
        let end = start + 2 + close + 2;
        let number = format!("1{}", "0".repeat(end - start - 1));
        s.replace_range(start..end, &number);
        masked = true;
        from = end;
    }
    masked.then(|| Rope::from(s.as_str()))
}

/// `edit` stretched to whole lines of `text` (the text after it): typing can
/// open or close a template, changing the mask anywhere on the edited lines.
pub(crate) fn widen(edit: InputEdit, text: &Rope) -> InputEdit {
    let row = edit.new_end_position.row;
    let line_end = text.line_end_offset(row);
    let rest = line_end.saturating_sub(edit.new_end_byte);
    InputEdit {
        start_byte: text.line_start_offset(edit.start_position.row),
        old_end_byte: edit.old_end_byte + rest,
        new_end_byte: line_end,
        start_position: Point::new(edit.start_position.row, 0),
        old_end_position: Point::new(
            edit.old_end_position.row,
            edit.old_end_position.column + rest,
        ),
        new_end_position: Point::new(row, edit.new_end_position.column + rest),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_one_line_templates_keeping_length() {
        let text = Rope::from("{\"a\": {{ID}},\n\"b\": \"x-{{ é }}\", {{\n}}\n}");
        let masked = mask(&text).unwrap().to_string();
        assert_eq!(masked, "{\"a\": 100000,\n\"b\": \"x-10000000\", {{\n}}\n}");
        assert_eq!(masked.len(), text.len());
        assert!(mask(&Rope::from("{\"a\": 1}")).is_none());
    }

    #[test]
    fn widens_to_the_edited_lines() {
        // `"a": {{ID}` + typed `}` on line 1 of `{\n"a": {{ID}},\n}`.
        let text = Rope::from("{\n\"a\": {{ID}},\n}");
        let edit = InputEdit {
            start_byte: 12,
            old_end_byte: 12,
            new_end_byte: 13,
            start_position: Point::new(1, 10),
            old_end_position: Point::new(1, 10),
            new_end_position: Point::new(1, 11),
        };
        let wide = widen(edit, &text);
        assert_eq!(
            (wide.start_byte, wide.old_end_byte, wide.new_end_byte),
            (2, 13, 14)
        );
        assert_eq!(wide.start_position, Point::new(1, 0));
        assert_eq!(wide.old_end_position, Point::new(1, 11));
        assert_eq!(wide.new_end_position, Point::new(1, 12));
    }
}
