//! The color editor's pure part: the colors of one theme in its file (a
//! `serde_json::Value`, so unknown keys and the key order survive a save),
//! setting one, and naming a copy.

use serde_json::Value;

/// One editable color: where it sits under the theme object, its hex.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub path: Vec<String>,
    pub hex: String,
}

impl Token {
    /// `background`, `editor.foreground`, `syntax · string`: what a row shows.
    pub fn label(&self) -> String {
        match self.path.as_slice() {
            [_, key] => key.clone(),
            [_, _, name, _] => name.clone(),
            p => p.join("."),
        }
    }
}

/// Group title → its colors, in file order: interface, palette (`base.*`),
/// editor, syntax.
pub fn groups(theme: &Value) -> Vec<(&'static str, Vec<Token>)> {
    let mut out: Vec<(&'static str, Vec<Token>)> = ["interface", "palette", "editor", "syntax"]
        .into_iter()
        .map(|g| (g, vec![]))
        .collect();
    let mut push = |g: usize, path: Vec<&str>, hex: &Value| {
        if let Some(hex) = hex.as_str() {
            out[g].1.push(Token {
                path: path.into_iter().map(str::to_string).collect(),
                hex: hex.to_string(),
            });
        }
    };
    if let Some(colors) = theme["colors"].as_object() {
        for (k, v) in colors {
            push(usize::from(k.starts_with("base.")), vec!["colors", k], v);
        }
    }
    if let Some(hl) = theme["highlight"].as_object() {
        for (k, v) in hl {
            match v.as_object() {
                None => push(2, vec!["highlight", k], v),
                Some(syntax) if k == "syntax" => {
                    for (name, style) in syntax {
                        push(
                            3,
                            vec!["highlight", "syntax", name, "color"],
                            &style["color"],
                        );
                    }
                }
                Some(_) => {}
            }
        }
    }
    out.retain(|(_, rows)| !rows.is_empty());
    out
}

/// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`, lowercased; `None` otherwise.
pub fn normalize(hex: &str) -> Option<String> {
    let h = hex.trim().strip_prefix('#')?;
    let ok = matches!(h.len(), 3 | 4 | 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit());
    ok.then(|| format!("#{}", h.to_ascii_lowercase()))
}

/// Set the color at `path` under `theme`; `false` (nothing changed) for a bad hex.
pub fn set_color(theme: &mut Value, path: &[String], hex: &str) -> bool {
    let Some(hex) = normalize(hex) else {
        return false;
    };
    let mut at = theme;
    for key in path {
        at = &mut at[key.as_str()];
    }
    *at = Value::String(hex);
    true
}

/// `<base>-copy.json` named `<name> copy`, numbered past any taken file or name.
pub fn copy_name(name: &str, taken_files: &[String], taken_names: &[String]) -> (String, String) {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    (1..)
        .map(|n| match n {
            1 => (format!("{slug}-copy.json"), format!("{name} copy")),
            n => (format!("{slug}-copy-{n}.json"), format!("{name} copy {n}")),
        })
        .find(|(f, n)| !taken_files.contains(f) && !taken_names.contains(n))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{copy_name, groups, normalize, set_color};

    fn theme() -> serde_json::Value {
        json!({
            "name": "T",
            "colors": { "background": "#111111", "base.red": "#ff0000", "foreground": "#eeeeee" },
            "highlight": {
                "editor.background": "#111111",
                "syntax": { "string": { "color": "#00ff00", "font_style": "italic" } }
            }
        })
    }

    #[test]
    fn groups_follow_the_file() {
        let g = groups(&theme());
        let names: Vec<_> = g.iter().map(|(n, rows)| (*n, rows.len())).collect();
        assert_eq!(
            names,
            [
                ("interface", 2),
                ("palette", 1),
                ("editor", 1),
                ("syntax", 1)
            ]
        );
        assert_eq!(g[0].1[1].label(), "foreground");
        assert_eq!(g[3].1[0].label(), "string");
    }

    #[test]
    fn set_color_keeps_the_rest_and_the_order() {
        let mut t = theme();
        let path = groups(&t)[3].1[0].path.clone();
        assert!(set_color(&mut t, &path, "#ABCDEF"));
        assert_eq!(t["highlight"]["syntax"]["string"]["font_style"], "italic");
        assert_eq!(t["highlight"]["syntax"]["string"]["color"], "#abcdef");
        let keys: Vec<_> = t["colors"].as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["background", "base.red", "foreground"]);
        let text = serde_json::to_string(&t).unwrap();
        assert!(text.find("\"name\"") < text.find("\"colors\""), "{text}");
    }

    #[test]
    fn bad_hex_changes_nothing() {
        let mut t = theme();
        let path = groups(&t)[0].1[0].path.clone();
        for bad in ["red", "#12", "#12345", "#ggg", "112233"] {
            assert!(!set_color(&mut t, &path, bad), "{bad}");
        }
        assert_eq!(t["colors"]["background"], "#111111");
        assert_eq!(normalize(" #FfF "), Some("#fff".into()));
        assert_eq!(normalize("#11223344"), Some("#11223344".into()));
    }

    #[test]
    fn copy_name_is_unique() {
        let files = ["yuki-console-copy.json".to_string()];
        assert_eq!(
            copy_name("Yuki Console", &files, &[]),
            (
                "yuki-console-copy-2.json".into(),
                "Yuki Console copy 2".into()
            )
        );
        let names = ["Abyss copy".to_string()];
        assert_eq!(copy_name("Abyss", &[], &names).0, "abyss-copy-2.json");
    }
}
