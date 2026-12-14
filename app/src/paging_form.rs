//! The JSON preview pager's two fields (`Paging`), on a request's settings tab
//! and a folder's tab. An empty field falls back (folder, then presumed); its
//! placeholder says to what.

use gpui_kit::component::{
    h_flex,
    input::{Input, InputState},
    Sizable as _,
};
use gpui_kit::*;
use yuki_core::Paging;

pub struct PagingForm {
    pub param: Entity<InputState>,
    pub total: Entity<InputState>,
    /// What the placeholders show; `None` until first set.
    shown: Option<Paging>,
}

/// Empty → `None`.
fn text(state: &Entity<InputState>, cx: &App) -> Option<String> {
    let v = state.read(cx).value().trim().to_string();
    (!v.is_empty()).then_some(v)
}

impl PagingForm {
    pub fn new<V: 'static>(p: &Paging, window: &mut Window, cx: &mut Context<V>) -> Self {
        let mut input = |v: &Option<String>| {
            let v = v.clone().unwrap_or_default();
            cx.new(|cx| InputState::new(window, cx).default_value(v))
        };
        let mut this = Self {
            param: input(&p.param),
            total: input(&p.total_path),
            shown: None,
        };
        this.inherit(&Paging::default(), window, cx);
        this
    }

    /// Placeholders: what an empty field falls back to. Cheap when unchanged,
    /// so a render can call it.
    pub fn inherit(&mut self, outer: &Paging, window: &mut Window, cx: &mut App) {
        if self.shown.as_ref() == Some(outer) {
            return;
        }
        self.shown = Some(outer.clone());
        let param = outer.param.clone().unwrap_or_else(|| t!("auto").into());
        let total = (outer.total_path.clone())
            .unwrap_or_else(|| t!("auto (e.g. pagination.totalPages)").into());
        self.param
            .update(cx, |s, cx| s.set_placeholder(param, window, cx));
        self.total
            .update(cx, |s, cx| s.set_placeholder(total, window, cx));
    }

    pub fn draft(&self, cx: &App) -> Paging {
        Paging {
            param: text(&self.param, cx),
            total_path: text(&self.total, cx),
        }
    }

    pub fn render(&self, faint: Hsla) -> impl IntoElement {
        let unit = |t: String| div().text_xs().text_color(faint).child(t);
        let field = |s: &Entity<InputState>, w: f32| div().w(px(w)).child(Input::new(s).xsmall());
        h_flex()
            .gap_2()
            .child(unit(t!("query").into_owned()))
            .child(field(&self.param, 110.))
            .child(unit(t!("page count at").into_owned()))
            .child(field(&self.total, 240.))
    }
}

/// Fields set, for the `settings N` / `pages N` labels.
pub fn count(p: &Paging) -> usize {
    usize::from(p.param.is_some()) + usize::from(p.total_path.is_some())
}
