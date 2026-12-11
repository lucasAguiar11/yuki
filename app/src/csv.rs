//! CSV response preview: RFC 4180 rows (quoted fields, `""` escapes,
//! newlines inside quotes), drawn by `table_view`.

use gpui_kit::*;

use crate::{editor::RequestEditor, table_view::Table};

/// Rows shown; past it the table says how many were left out.
/// ponytail: a cap, not virtualization — swap for `uniform_list` if huge CSVs matter.
pub const MAX_ROWS: usize = 1000;

pub fn parse(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell) = (vec![], vec![], String::new());
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            (true, '"') => quoted = false,
            (true, c) => cell.push(c),
            (false, '"') if cell.is_empty() => quoted = true,
            (false, ',') => row.push(std::mem::take(&mut cell)),
            (false, '\r') => {}
            (false, '\n') => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            (false, c) => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

pub fn is_csv(content_type: &str) -> bool {
    matches!(content_type, "text/csv" | "application/csv")
}

pub fn render(text: &str, editor: &RequestEditor, cx: &mut Context<RequestEditor>) -> AnyElement {
    let mut rows = parse(text);
    let hidden = rows.len().saturating_sub(MAX_ROWS);
    rows.truncate(MAX_ROWS);
    // CSV has no types: a column whose every value parses as a number.
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let numbers = (0..cols)
        .map(|c| {
            let mut values = rows
                .iter()
                .skip(1)
                .filter_map(|r| r.get(c))
                .filter(|s| !s.is_empty())
                .peekable();
            values.peek().is_some() && values.all(|s| s.parse::<f64>().is_ok())
        })
        .collect();
    let table = Table {
        rows,
        hidden,
        numbers,
    };
    let shown: Vec<_> = table.rows.iter().enumerate().skip(1).collect();
    crate::table_view::render_rows(&table, &shown, "", editor, cx)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn quotes_commas_and_newlines() {
        let rows = parse("id,name\r\n1,\"Silva, Ana\"\n2,\"say \"\"hi\"\"\nbye\"\n3,");
        assert_eq!(rows[0], ["id", "name"]);
        assert_eq!(rows[1], ["1", "Silva, Ana"]);
        assert_eq!(rows[2], ["2", "say \"hi\"\nbye"]);
        assert_eq!(rows[3], ["3", ""]);
        assert_eq!(rows.len(), 4);
    }
}
