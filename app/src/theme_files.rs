//! Settings → theme, the files side: load the shown theme's JSON, duplicate,
//! rename and delete user themes in `<data dir>/themes/`.

use gpui_kit::component::input::InputState;
use gpui_kit::*;
use serde_json::{json, Value};

use crate::{
    theme_editor::copy_name,
    theme_settings::{Doc, ThemeSection},
    themes::{self, Themes},
};

impl ThemeSection {
    /// Copy the shown theme into the user folder and use the copy.
    pub fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let dir = themes::dir();
        let files: Vec<String> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        let taken: Vec<String> = cx
            .global::<Themes>()
            .list
            .iter()
            .map(|e| e.config.name.to_string())
            .collect();
        let (file, name) = copy_name(&doc.name, &files, &taken);
        let mut theme = doc.theme().clone();
        theme["name"] = json!(name);
        let set = json!({ "name": name, "themes": [theme] });
        let path = dir.join(file);
        let written = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|_| {
                yuki_storage::write_atomic(
                    &path,
                    serde_json::to_string_pretty(&set).unwrap_or_default(),
                )
                .map_err(|e| e.to_string())
            });
        if let Err(e) = written {
            self.error = e.into();
            return cx.notify();
        }
        let mode = doc.mode;
        cx.set_global(Themes::from(themes::read(&dir)));
        self.set_theme(mode, Some(name), cx);
        self.sync(window, cx);
        // Duplicating is how editing starts: open the editor on the copy.
        self.editing = true;
    }

    pub fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let name = doc.name.to_string();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        input.update(cx, |s, cx| s.focus(window, cx));
        self.rename = Some(input);
        cx.notify();
    }

    pub fn finish_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.rename.take() else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        let Some(doc) = self.doc.as_mut() else { return };
        let taken = cx
            .global::<Themes>()
            .list
            .iter()
            .any(|e| e.config.name == name);
        let Some(path) = doc.path.clone().filter(|_| !name.is_empty() && !taken) else {
            return cx.notify();
        };
        doc.file["themes"][doc.index]["name"] = json!(name);
        let text = serde_json::to_string_pretty(&doc.file).unwrap_or_default();
        if let Err(e) = yuki_storage::write_atomic(&path, text) {
            self.error = e.to_string().into();
            return cx.notify();
        }
        let mode = doc.mode;
        cx.set_global(Themes::from(themes::read(&themes::dir())));
        self.set_theme(mode, Some(name), cx);
        let editing = self.editing;
        self.doc = None;
        self.sync(window, cx);
        self.editing = editing;
    }

    /// Drop the shown user theme from its file (the file goes with its last
    /// theme); its mode falls back to the bundled one.
    pub fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.take() else { return };
        let Some(path) = doc.path.clone() else {
            self.doc = Some(doc);
            return;
        };
        let mut file = doc.file;
        let left = file["themes"].as_array_mut().map_or(0, |t| {
            t.remove(doc.index);
            t.len()
        });
        let done = if left == 0 {
            std::fs::remove_file(&path).map_err(|e| e.to_string())
        } else {
            yuki_storage::write_atomic(
                &path,
                serde_json::to_string_pretty(&file).unwrap_or_default(),
            )
            .map_err(|e| e.to_string())
        };
        if let Err(e) = done {
            self.error = e.into();
        }
        cx.set_global(Themes::from(themes::read(&themes::dir())));
        self.set_theme(doc.mode, None, cx);
        self.sync(window, cx);
    }
}

/// The theme `name` as its file holds it.
pub(crate) fn load(name: &str, cx: &App) -> Option<Doc> {
    let entry = cx
        .global::<Themes>()
        .list
        .iter()
        .find(|e| e.config.name == name)?;
    let file: Value = match &entry.path {
        None => themes::BUNDLED
            .iter()
            .filter_map(|t| serde_json::from_str::<Value>(t).ok())
            .find(|f| {
                f["themes"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|t| t["name"] == name))
            })?,
        // shortcut: read on the UI thread; theme files are a few KB, move it off if they grow.
        Some(p) => serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?,
    };
    let index = file["themes"]
        .as_array()?
        .iter()
        .position(|t| t["name"] == name)?;
    Some(Doc {
        name: entry.config.name.clone(),
        mode: entry.config.mode,
        path: entry.path.clone(),
        file,
        index,
    })
}
