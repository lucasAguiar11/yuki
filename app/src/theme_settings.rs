//! Settings → theme: the mode, a theme per mode (picked from cards), and the
//! color editor of the one in use, opened on demand (render in
//! `theme_editor_view.rs`). Bundled themes are read-only: "duplicate"
//! copies one into `<data dir>/themes/` to edit it.

use std::path::PathBuf;

use gpui_kit::component::{
    color_picker::{ColorPickerEvent, ColorPickerState},
    input::{InputEvent, InputState},
    slider::{SliderEvent, SliderState},
    ActiveTheme as _, ThemeConfig, ThemeMode,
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
    /// The color editor is open.
    pub editing: bool,
    pub doc: Option<Doc>,
    /// The color row being edited (its path under the theme).
    pub selected: Option<Vec<String>>,
    pub hex: Entity<InputState>,
    pub picker: Entity<ColorPickerState>,
    /// Glass, 0 (off) to `GLASS_MAX` percent.
    pub glass: Entity<SliderState>,
    pub rename: Option<Entity<InputState>>,
    pub error: SharedString,
    save: Option<Task<()>>,
    _subs: Vec<Subscription>,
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

/// Past this the content behind competes with the text.
const GLASS_MAX: f32 = 70.;

impl ThemeSection {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hex = cx.new(|cx| InputState::new(window, cx).placeholder("#rrggbb"));
        let picker = cx.new(|cx| ColorPickerState::new(window, cx));
        let glass_now = cx.global::<Prefs>().glass.unwrap_or(0) as f32;
        let glass = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(GLASS_MAX)
                .step(1.)
                .default_value(glass_now)
        });
        let _subs = vec![
            cx.subscribe_in(&hex, window, |this, input, ev: &InputEvent, window, cx| {
                if let InputEvent::Change = ev {
                    let text = input.read(cx).value().to_string();
                    // The picker's swatch follows what's typed.
                    if let Some(c) = color_of(&text) {
                        this.picker.update(cx, |s, cx| s.set_value(c, window, cx));
                    }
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
            // Live while dragging, saved on release.
            cx.subscribe(&glass, |this, _, ev: &SliderEvent, cx| {
                let (SliderEvent::Change(v) | SliderEvent::Release(v)) = ev;
                let pct = v.start().round() as u8;
                this.set_glass(
                    (pct > 0).then_some(pct),
                    matches!(ev, SliderEvent::Release(_)),
                    cx,
                );
            }),
            // Another window or the folder changed the list.
            cx.observe_global_in::<Themes>(window, |this, window, cx| this.sync(window, cx)),
        ];
        let mut this = Self {
            editing: false,
            doc: None,
            selected: None,
            hex,
            picker,
            glass,
            rename: None,
            error: "".into(),
            save: None,
            _subs,
        };
        this.sync(window, cx);
        this
    }

    /// The shown theme back in step with the one in use.
    pub fn sync(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let active = cx.theme().theme_name().clone();
        if self.doc.as_ref().map(|d| &d.name) != Some(&active) {
            self.doc = load(&active, cx);
            self.selected = None;
            self.rename = None;
            self.editing = false;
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

    pub fn set_glass(&mut self, glass: Option<u8>, save: bool, cx: &mut Context<Self>) {
        let p = cx.global_mut::<Prefs>();
        let changed = p.glass != glass;
        p.glass = glass;
        let prefs = p.clone();
        if save {
            self.applied(prefs, cx);
        } else if changed {
            themes::apply(cx);
            cx.notify();
        }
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
