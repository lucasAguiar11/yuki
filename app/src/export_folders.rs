//! Folder picker of the export screen: which subtrees go in the file.

use gpui_kit::component::{checkbox::Checkbox, h_flex, Disableable as _};
use gpui_kit::*;
use yuki_core::ApiFolder;

use crate::export_view::ExportScreen;

impl ExportScreen {
    /// Checked folders under no checked ancestor (the rest ride along).
    pub(crate) fn picked(&self) -> Vec<&ApiFolder> {
        self.folders
            .iter()
            .filter(|f| self.checked.contains(&f.id) && !self.inside_checked(f))
            .collect()
    }

    pub(crate) fn inside_checked(&self, f: &ApiFolder) -> bool {
        let mut parent = f.folder_id.as_deref();
        while let Some(id) = parent {
            if self.checked.contains(id) {
                return true;
            }
            parent = self
                .folders
                .iter()
                .find(|p| p.id == id)
                .and_then(|p| p.folder_id.as_deref());
        }
        false
    }

    /// Folder rows in tree order; under a checked folder they show checked
    /// and locked, since the subtree goes along.
    pub(crate) fn rows(
        &self,
        parent: Option<&str>,
        depth: usize,
        out: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        let mut kids: Vec<_> = self
            .folders
            .iter()
            .filter(|f| f.folder_id.as_deref() == parent)
            .collect();
        kids.sort_by(|a, b| a.order.total_cmp(&b.order));
        for f in kids {
            let id = f.id.clone();
            let locked = self.inside_checked(f);
            out.push(
                h_flex()
                    .pl(px(depth as f32 * 16.))
                    .h(px(24.))
                    .child(
                        Checkbox::new(SharedString::from(format!("exp-f-{id}")))
                            .checked(locked || self.checked.contains(&id))
                            .disabled(locked)
                            .label(f.name.clone())
                            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                if *on {
                                    this.checked.insert(id.clone());
                                } else {
                                    this.checked.remove(&id);
                                }
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            );
            self.rows(Some(&f.id), depth + 1, out, cx);
        }
    }
}
