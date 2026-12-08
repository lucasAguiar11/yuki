//! Themes: the bundled ones (`themes/yuki-console.json`) plus the user's
//! `<data dir>/themes/*.json` (gpui-kit's theme file format), which one each
//! mode uses, and applying it. User files are read at launch and again when a
//! window gets focus and the folder changed — gpui's own watcher would clear
//! the bundled themes and not re-apply the active one.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeConfig, ThemeMode, ThemeSet};
use gpui_kit::*;

use crate::{
    backend,
    prefs::{Appearance, Prefs},
    theme_settings::{color_of, hex_of},
};

/// Yuki's own themes, then the classics (well-known palettes mapped onto the
/// same keys).
pub const BUNDLED: [&str; 2] = [
    include_str!("../themes/yuki-console.json"),
    include_str!("../themes/classics.json"),
];

#[derive(Clone)]
pub struct Entry {
    pub config: Rc<ThemeConfig>,
    /// Its file; `None` = bundled (read-only).
    pub path: Option<PathBuf>,
}

type Stamp = Vec<(PathBuf, Option<SystemTime>)>;

/// The user folder as read: themes with their file, files that didn't parse.
pub struct Read {
    found: Vec<(ThemeConfig, PathBuf)>,
    skipped: Vec<String>,
    stamp: Stamp,
}

pub struct Themes {
    /// Bundled first, then the user's by name.
    pub list: Vec<Entry>,
    /// `file: error` for each file left out.
    pub skipped: Vec<String>,
    stamp: Stamp,
}

impl Global for Themes {}

pub fn dir() -> PathBuf {
    backend::data_dir().join("themes")
}

fn stamp(dir: &Path) -> Stamp {
    let mut files: Stamp = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| {
            let at = p.metadata().and_then(|m| m.modified()).ok();
            (p, at)
        })
        .collect();
    files.sort();
    files
}

pub fn read(dir: &Path) -> Read {
    let stamp = stamp(dir);
    let (mut found, mut skipped) = (vec![], vec![]);
    for (path, _) in &stamp {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let set = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<ThemeSet>(&t).map_err(|e| e.to_string()));
        match set {
            Ok(set) => found.extend(set.themes.into_iter().map(|t| (t, path.clone()))),
            Err(e) => skipped.push(format!("{name}: {e}")),
        }
    }
    Read {
        found,
        skipped,
        stamp,
    }
}

fn bundled() -> Vec<ThemeConfig> {
    BUNDLED
        .iter()
        .filter_map(|text| serde_json::from_str::<ThemeSet>(text).ok())
        .flat_map(|s| s.themes)
        .collect()
}

/// A user theme can't take a bundled name (or one already taken): bundled
/// names stay what prefs point at.
fn build(bundled: Vec<ThemeConfig>, mut found: Vec<(ThemeConfig, PathBuf)>) -> Vec<Entry> {
    found.sort_by_key(|f| f.0.name.to_lowercase());
    let mut list: Vec<Entry> = bundled
        .into_iter()
        .map(|c| Entry {
            config: Rc::new(c),
            path: None,
        })
        .collect();
    for (config, path) in found {
        if !list.iter().any(|e| e.config.name == config.name) {
            list.push(Entry {
                config: Rc::new(config),
                path: Some(path),
            });
        }
    }
    list
}

impl From<Read> for Themes {
    fn from(r: Read) -> Self {
        Themes {
            list: build(bundled(), r.found),
            skipped: r.skipped,
            stamp: r.stamp,
        }
    }
}

/// `name` when it's a theme of `mode`, else the first bundled one of `mode`.
pub fn pick<'a>(list: &'a [Entry], mode: ThemeMode, name: Option<&str>) -> Option<&'a Entry> {
    let of_mode = |e: &&Entry| e.config.mode == mode;
    name.and_then(|n| list.iter().filter(of_mode).find(|e| e.config.name == n))
        .or_else(|| list.iter().filter(of_mode).find(|e| e.path.is_none()))
}

pub fn mode(pref: Appearance, cx: &App) -> ThemeMode {
    match pref {
        Appearance::System => cx.window_appearance().into(),
        Appearance::Light => ThemeMode::Light,
        Appearance::Dark => ThemeMode::Dark,
    }
}

/// Launch: read the folder, install the bundled dark theme (its typography
/// is what font prefs fall back to — `Prefs::init` reads it next).
pub fn init(cx: &mut App) {
    let themes = Themes::from(read(&dir()));
    if let Some(dark) = pick(&themes.list, ThemeMode::Dark, None) {
        Theme::global_mut(cx).dark_theme = dark.config.clone();
    }
    cx.set_global(themes);
    Theme::change(ThemeMode::Dark, None, cx);
}

/// The prefs' themes (under the glass pref) and mode, then the font prefs over them.
pub fn apply(cx: &mut App) {
    let prefs = cx.global::<Prefs>().clone();
    let list = &cx.global::<Themes>().list;
    let pick = |mode, name: &Option<String>| {
        pick(list, mode, name.as_deref()).map(|e| glassy(&e.config, prefs.glass))
    };
    let (dark, light) = (
        pick(ThemeMode::Dark, &prefs.dark_theme),
        pick(ThemeMode::Light, &prefs.light_theme),
    );
    let mode = mode(prefs.theme_mode, cx);
    let theme = Theme::global_mut(cx);
    if let Some(dark) = dark {
        theme.dark_theme = dark;
    }
    if let Some(light) = light {
        theme.light_theme = light;
    }
    Theme::change(mode, None, cx);
    prefs.apply(cx);
    // Deferred: a theme picked in a window runs inside that window's update,
    // which can't be updated again until it returns.
    cx.defer(|cx| {
        let backdrop = backdrop(cx);
        for window in cx.windows() {
            _ = window.update(cx, |_, window, _| {
                window.set_background_appearance(backdrop)
            });
        }
    });
}

/// Glass over a theme: its background lets `glass`% through, and the bars,
/// tabs, lists and code editors show that one background (layers would add up
/// to opaque again).
fn glassy(config: &Rc<ThemeConfig>, glass: Option<u8>) -> Rc<ThemeConfig> {
    let Some(glass) = glass else {
        return config.clone();
    };
    let mut c = (**config).clone();
    let colors = &mut c.colors;
    let with_alpha = |a: f32| {
        let bg = colors.background.as_deref().and_then(color_of)?;
        Some(hex_of(Hsla { a, ..bg }).into())
    };
    let (background, tab_active) = (with_alpha(1. - glass as f32 / 100.), with_alpha(0.4));
    colors.background = background.or(colors.background.take());
    colors.tab_active = tab_active.or(colors.tab_active.take());
    for slot in [
        &mut colors.sidebar,
        &mut colors.title_bar,
        &mut colors.status_bar,
        &mut colors.tab,
        &mut colors.tab_bar,
        &mut colors.list,
        &mut colors.list_even,
        &mut colors.list_head,
    ] {
        *slot = Some("#00000000".into());
    }
    if let Some(h) = c.highlight.as_mut() {
        h.editor_background = Some(transparent_black());
    }
    Rc::new(c)
}

/// A theme whose background lets some through (glass) gets the desktop
/// blurred behind the window; the others stay opaque.
pub fn backdrop(cx: &App) -> WindowBackgroundAppearance {
    if cx.theme().background.a < 1. {
        WindowBackgroundAppearance::Blurred
    } else {
        WindowBackgroundAppearance::Opaque
    }
}

/// Window focus: re-read the folder off the UI thread if it changed.
pub fn reload(cx: &mut App) {
    let known = cx.global::<Themes>().stamp.clone();
    let dir = dir();
    cx.spawn(async move |cx| {
        let read = cx
            .background_spawn(async move { (stamp(&dir) != known).then(|| read(&dir)) })
            .await;
        if let Some(read) = read {
            cx.update(|cx| {
                cx.set_global(Themes::from(read));
                apply(cx);
            });
        }
    })
    .detach();
}

/// The editor's live edit of `path`'s theme `name`.
pub fn replace(name: &str, config: ThemeConfig, cx: &mut App) {
    let themes = cx.global_mut::<Themes>();
    if let Some(e) = themes.list.iter_mut().find(|e| e.config.name == name) {
        e.config = Rc::new(config);
    }
    apply(cx);
}

/// Our own write: the next focus needn't re-read it.
pub fn note_written(cx: &mut App) {
    let dir = dir();
    cx.global_mut::<Themes>().stamp = stamp(&dir);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use gpui_kit::component::ThemeMode;
    use serde_json::Value;

    use super::{build, bundled, glassy, pick, read, BUNDLED};

    fn user(name: &str, mode: &str) -> (gpui_kit::component::ThemeConfig, PathBuf) {
        let json = format!(r#"{{ "name": "{name}", "mode": "{mode}", "colors": {{}} }}"#);
        (
            serde_json::from_str(&json).unwrap(),
            PathBuf::from(format!("{name}.json")),
        )
    }

    #[test]
    fn list_puts_bundled_first_and_keeps_their_names() {
        let list = build(
            bundled(),
            vec![
                user("zed", "dark"),
                user("Yuki Console", "dark"),
                user("Abyss", "dark"),
            ],
        );
        let names: Vec<_> = list.iter().map(|e| e.config.name.to_string()).collect();
        assert_eq!(names[..2], ["Yuki Console", "Yuki OLED"]);
        assert_eq!(names[names.len() - 2..], ["Abyss", "zed"]);
        assert_eq!(names.iter().filter(|n| *n == "Yuki Console").count(), 1);
        assert!(list[0].path.is_none(), "the bundled one wins its name");
    }

    #[test]
    fn glass_sets_the_background_alpha_and_clears_the_layers_over_it() {
        let console = std::rc::Rc::new(bundled().swap_remove(0));
        let glass = glassy(&console, Some(30));
        assert_eq!(glass.colors.background.as_deref(), Some("#17181cb3"));
        assert_eq!(glass.colors.sidebar.as_deref(), Some("#00000000"));
        assert_eq!(glass.colors.tab_active.as_deref(), Some("#17181c66"));
        let off = glassy(&console, None);
        assert!(
            std::rc::Rc::ptr_eq(&off, &console),
            "off leaves the theme as is"
        );
    }

    #[test]
    fn pick_falls_back_to_the_bundled_theme_of_the_mode() {
        let list = build(
            bundled(),
            vec![user("Abyss", "dark"), user("Sand", "light")],
        );
        let name = |m, n| pick(&list, m, n).unwrap().config.name.to_string();
        assert_eq!(name(ThemeMode::Dark, Some("Abyss")), "Abyss");
        assert_eq!(name(ThemeMode::Dark, None), "Yuki Console");
        assert_eq!(name(ThemeMode::Dark, Some("gone")), "Yuki Console");
        // A light theme named for the dark slot doesn't land there.
        assert_eq!(name(ThemeMode::Dark, Some("Sand")), "Yuki Console");
        assert_eq!(name(ThemeMode::Light, None), "Yuki Paper");
    }

    #[test]
    fn invalid_file_is_skipped_with_its_name() {
        let dir = std::env::temp_dir().join(format!("yuki-themes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("ok.json"),
            r#"{"name":"s","themes":[{"name":"Ok","mode":"dark","colors":{}}]}"#,
        )
        .unwrap();
        std::fs::write(dir.join("bad.json"), "{ nope").unwrap();
        std::fs::write(dir.join("notes.txt"), "ignored").unwrap();
        let r = read(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(r.found.len(), 1);
        assert_eq!(r.skipped.len(), 1);
        assert!(r.skipped[0].starts_with("bad.json: "), "{:?}", r.skipped);
    }

    fn luminance(hex: &str) -> f64 {
        let c = |i: usize| {
            let v = u8::from_str_radix(&hex[i..i + 2], 16).unwrap() as f64 / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * c(1) + 0.7152 * c(3) + 0.0722 * c(5)
    }

    #[test]
    fn paper_meaning_colors_are_readable() {
        let v: Value = serde_json::from_str(BUNDLED[0]).unwrap();
        let paper = v["themes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "Yuki Paper")
            .unwrap();
        let color = |k: &str| paper["colors"][k].as_str().unwrap().to_string();
        let bg = luminance(&color("background"));
        for k in [
            "base.red",
            "base.green",
            "base.yellow",
            "base.blue",
            "base.magenta",
            "base.cyan",
            "muted.foreground",
        ] {
            let fg = luminance(&color(k));
            let ratio = (bg.max(fg) + 0.05) / (bg.min(fg) + 0.05);
            assert!(ratio >= 4.5, "{k}: {ratio:.2}");
        }
    }

    /// A theme missing a key falls back to gpui's default for it: an odd
    /// color in the middle of the theme. Every bundled one has all of them.
    #[test]
    fn bundled_themes_are_complete_and_unique() {
        let all: Vec<Value> = BUNDLED
            .iter()
            .flat_map(|t| {
                serde_json::from_str::<Value>(t).unwrap()["themes"]
                    .as_array()
                    .unwrap()
                    .clone()
            })
            .collect();
        let keys = |t: &Value| {
            t["colors"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect::<Vec<_>>()
        };
        let syntax = |t: &Value| t["highlight"]["syntax"].as_object().unwrap().len();
        for t in &all {
            assert_eq!(keys(t), keys(&all[0]), "{}", t["name"]);
            assert_eq!(syntax(t), syntax(&all[0]), "{}", t["name"]);
        }
        let mut names: Vec<_> = all.iter().map(|t| t["name"].to_string()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all.len());
        assert_eq!(bundled().len(), all.len(), "every bundled theme parses");
    }
}
