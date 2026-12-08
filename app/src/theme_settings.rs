//! Settings → theme: the mode, a theme per mode, and the color editor of the
//! one in use (render in `theme_editor_view.rs`). Bundled themes are
//! read-only: "duplicate" copies one into `<data dir>/themes/` to edit it.

use std::path::PathBuf;

use gpui_kit::component::{
    color_picker::{ColorPickerEvent, ColorPickerState},
    input::{InputEvent, InputState},
    searchable_list::SearchableVec,
    select::{SelectEvent, SelectState},
    ActiveTheme as _, IndexPath, ThemeConfig, ThemeMode,
};
use gpui_kit::*;
use serde_json::Value;

use crate::{
    prefs::{Appearance, Prefs},
    settings::AUTOSAVE_DELAY,
    theme_editor::{normalize, set_color},
    theme_files::load,
    themes::{self, Themes},
};

type NameSelect = SelectState<SearchableVec<SharedString>>;

/// The theme being shown: its file's JSON, and where the theme sits in it.
pub struct Doc {
    pub name: SharedString,
    pub mode: ThemeMode,
    /// `None` = bundled.
    pub path: Option<PathBuf>,
    pub file: Value,
    pub index: usize,
}

impl Doc {
    pub fn theme(&self) -> &Value {
        &self.file["themes"][self.index]
    }
}

pub struct ThemeSection {
    pub dark: Entity<NameSelect>,
    pub light: Entity<NameSelect>,
    pub doc: Option<Doc>,
    /// The color row being edited (its path under the theme).
    pub selected: Option<Vec<String>>,
    pub hex: Entity<InputState>,
    pub picker: Entity<ColorPickerState>,
    pub rename: Option<Entity<InputState>>,
    pub error: SharedString,
    save: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

fn names(mode: ThemeMode, cx: &App) -> Vec<SharedString> {
    let list = &cx.global::<Themes>().list;
    list.iter()
        .filter(|e| e.config.mode == mode)
        .map(|e| e.config.name.clone())
        .collect()
}

pub fn hex_of(c: Hsla) -> String {
    let c = Rgba::from(c);
    let b = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    let mut s = format!("#{:02x}{:02x}{:02x}", b(c.r), b(c.g), b(c.b));
    if c.a < 1. {
        s += &format!("{:02x}", b(c.a));
    }
    s
}

pub fn color_of(hex: &str) -> Option<Hsla> {
    Rgba::try_from(normalize(hex)?.as_str())
        .ok()
        .map(Hsla::from)
}

impl ThemeSection {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let select = |mode, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| SelectState::new(SearchableVec::new(names(mode, cx)), None, window, cx))
        };
        let (dark, light) = (
            select(ThemeMode::Dark, window, cx),
            select(ThemeMode::Light, window, cx),
        );
        let hex = cx.new(|cx| InputState::new(window, cx).placeholder("#rrggbb"));
        let picker = cx.new(|cx| ColorPickerState::new(window, cx));
        let on_pick = |mode| {
            move |this: &mut Self,
                  _,
                  ev: &SelectEvent<SearchableVec<SharedString>>,
                  cx: &mut Context<Self>| {
                if let SelectEvent::Confirm(Some(name)) = ev {
                    this.set_theme(mode, Some(name.to_string()), cx);
                }
            }
        };
        let _subs = vec![
            cx.subscribe(&dark, on_pick(ThemeMode::Dark)),
            cx.subscribe(&light, on_pick(ThemeMode::Light)),
            cx.subscribe(&hex, |this, input, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let text = input.read(cx).value().to_string();
                    this.edit(&text, cx);
                }
            }),
            cx.subscribe_in(
                &picker,
                window,
                |this, _, ev: &ColorPickerEvent, window, cx| {
                    if let ColorPickerEvent::Change(Some(c)) = ev {
                        let text = hex_of(*c);
                        this.hex
                            .update(cx, |s, cx| s.set_value(text.clone(), window, cx));
                        this.edit(&text, cx);
                    }
                },
            ),
            // Another window or the folder changed the list: the selects follow.
            cx.observe_global_in::<Themes>(window, |this, window, cx| this.sync(window, cx)),
        ];
        let mut this = Self {
            dark,
            light,
            doc: None,
            selected: None,
            hex,
            picker,
            rename: None,
            error: "".into(),
            save: None,
            _subs,
        };
        this.sync(window, cx);
        this
    }

    /// Selects and the shown theme back in step with prefs and the list.
    pub fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prefs = cx.global::<Prefs>().clone();
        for (mode, select) in [
            (ThemeMode::Dark, self.dark.clone()),
            (ThemeMode::Light, self.light.clone()),
        ] {
            let list = names(mode, cx);
            let current = themes::pick(
                &cx.global::<Themes>().list,
                mode,
                match mode {
                    ThemeMode::Dark => prefs.dark_theme.as_deref(),
                    ThemeMode::Light => prefs.light_theme.as_deref(),
                },
            )
            .map(|e| e.config.name.clone());
            let at = list.iter().position(|n| Some(n) == current.as_ref());
            select.update(cx, |s, cx| {
                s.set_items(SearchableVec::new(list), window, cx);
                s.set_selected_index(at.map(IndexPath::new), window, cx);
            });
        }
        let active = cx.theme().theme_name().clone();
        if self.doc.as_ref().map(|d| &d.name) != Some(&active) {
            self.doc = load(&active, cx);
            self.selected = None;
            self.rename = None;
        }
        cx.notify();
    }

    pub fn set_mode(&mut self, mode: Appearance, cx: &mut Context<Self>) {
        let prefs = {
            let p = cx.global_mut::<Prefs>();
            p.theme_mode = mode;
            p.clone()
        };
        self.applied(prefs, cx);
    }

    pub(crate) fn set_theme(
        &mut self,
        mode: ThemeMode,
        name: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let prefs = {
            let p = cx.global_mut::<Prefs>();
            match mode {
                ThemeMode::Dark => p.dark_theme = name,
                ThemeMode::Light => p.light_theme = name,
            }
            p.clone()
        };
        self.applied(prefs, cx);
    }

    /// Apply, save prefs; `sync` follows on the next render.
    fn applied(&mut self, prefs: Prefs, cx: &mut Context<Self>) {
        themes::apply(cx);
        self.write(cx.background_spawn(async move { prefs.save() }), cx);
        cx.notify();
    }

    fn write(
        &mut self,
        task: Task<Result<(), impl std::fmt::Display + 'static>>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            if let Err(e) = task.await {
                _ = this.update(cx, |s, cx| {
                    s.error = t!("save failed: %{e}", e = e).into_owned().into();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn select_row(
        &mut self,
        path: Vec<String>,
        hex: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected = Some(path);
        let text = hex.to_string();
        self.hex.update(cx, |s, cx| s.set_value(text, window, cx));
        if let Some(c) = color_of(hex) {
            self.picker.update(cx, |s, cx| s.set_value(c, window, cx));
        }
        cx.notify();
    }

    /// A color typed or picked: live in the app, on disk after a pause.
    fn edit(&mut self, hex: &str, cx: &mut Context<Self>) {
        let (Some(doc), Some(path)) = (self.doc.as_mut(), self.selected.as_ref()) else {
            return;
        };
        let Some(file) = doc.path.clone() else { return };
        if !set_color(&mut doc.file["themes"][doc.index], path, hex) {
            return;
        }
        match serde_json::from_value::<ThemeConfig>(doc.theme().clone()) {
            Ok(config) => themes::replace(&doc.name, config, cx),
            Err(e) => self.error = e.to_string().into(),
        }
        let text = serde_json::to_string_pretty(&doc.file).unwrap_or_default();
        self.save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOSAVE_DELAY).await;
            let write = cx.background_spawn(async move { yuki_storage::write_atomic(file, text) });
            let result = write.await;
            _ = this.update(cx, |s, cx| {
                match result {
                    Ok(()) => themes::note_written(cx),
                    Err(e) => s.error = t!("save failed: %{e}", e = e).into_owned().into(),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
