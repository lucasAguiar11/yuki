use gpui_kit::component::{
    h_flex,
    menu::{ContextMenuExt as _, PopupMenu},
    ActiveTheme as _, Icon, IconName, Sizable as _,
};
use gpui_kit::{prelude::FluentBuilder as _, *};

use crate::{moving::Dragged, sidebar::item, ui, workspace::Yuki};

/// Payload of a tab being dragged (its index). Distinct from sidebar
/// `Dragged` so a tab dropped on the tree doesn't move the request.
struct DraggedTab(usize);

/// Open requests as a terse strip: `GET photos •`. The active tab merges into
/// the document; dirty shows `•`, which turns into × on hover.
pub fn render(yuki: &Yuki, cx: &mut Context<Yuki>) -> impl IntoElement {
    // Bring the shown tab into view once per change (not every frame, or a
    // manual scroll of the strip would snap back). Not before the strip has
    // been laid out: against zero bounds the scroll lands wrong (startup,
    // first tab), so ask for one more frame. The scope tab follows the
    // request tabs, so its child index is `tabs.len()`.
    let shown = (yuki.active, yuki.scope_active, yuki.tabs.len());
    if yuki.tabs_revealed.get() != Some(shown) {
        if yuki.tabs_scroll.bounds().size.width > px(0.) {
            yuki.tabs_revealed.set(Some(shown));
            let ix = if yuki.scope_active {
                yuki.tabs.len()
            } else {
                yuki.active
            };
            yuki.tabs_scroll.scroll_to_item(ix);
        } else {
            cx.notify();
        }
    }
    let screen = yuki.screen_label();
    let on_screen = screen.is_some();
    let theme = cx.theme();
    let drop_line = theme.ring;
    let last = yuki.tabs.len().saturating_sub(1);
    let this = cx.entity().downgrade();
    let tabs = yuki.tabs.iter().enumerate().map(|(ix, editor)| {
        let e = editor.read(cx);
        let active = ix == yuki.active && !yuki.scope_active && !on_screen;
        let group = SharedString::from(format!("tab-{ix}"));
        let close = div()
            .id(("close", ix))
            .size(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius)
            .text_color(theme.muted_foreground)
            .hover(|s| s.bg(theme.secondary_hover).text_color(theme.foreground))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.close_tab(ix, window, cx)
            }));
        let close = if e.dirty {
            close
                .child(
                    div()
                        .group_hover(group.clone(), |s| s.invisible())
                        .child("•"),
                )
                .into_any_element()
        } else {
            close
                .when(!active, |s| {
                    s.invisible().group_hover(group.clone(), |s| s.visible())
                })
                .child(IconName::Close)
                .into_any_element()
        };
        h_flex()
            .id(ix)
            .group(group.clone())
            .h_full()
            .pl_3()
            .pr_1p5()
            .gap_2()
            .text_xs()
            .cursor_pointer()
            .border_r_1()
            .border_color(theme.border)
            .when(active, |s| s.bg(theme.tab_active))
            .when(!active, |s| s.border_b_1())
            .text_color(if active {
                theme.tab_active_foreground
            } else {
                theme.tab_foreground
            })
            .hover(|s| s.text_color(theme.foreground))
            .child(
                div()
                    .font_family(theme.mono_font_family.clone())
                    .text_color(ui::method_color(&e.saved.method, cx))
                    .child(ui::method_short(&e.saved.method).to_string()),
            )
            .child(e.saved.name.clone())
            .child(close)
            .on_drag(DraggedTab(ix), {
                let name = e.saved.name.clone();
                move |_, grab, _, cx| {
                    let name = name.clone().into();
                    cx.new(|_| Dragged {
                        id: SharedString::default(),
                        name,
                        grab,
                    })
                }
            })
            // Insertion line on the side the tab lands.
            .drag_over::<DraggedTab>(move |s, d, _, _| {
                if d.0 > ix {
                    s.border_l_2().border_color(drop_line)
                } else if d.0 < ix {
                    s.border_r_2().border_color(drop_line)
                } else {
                    s
                }
            })
            .on_drop(cx.listener(move |this, d: &DraggedTab, _, cx| this.move_tab(d.0, ix, cx)))
            .on_click(cx.listener(move |this, _, window, cx| this.activate_tab(ix, window, cx)))
            .context_menu({
                let this = this.clone();
                move |m, _, _| menu(m, &this, ix, last)
            })
    });
    // The folder/workspace tab, after the requests.
    let scope = yuki.scope_label(cx).map(|label| {
        let active = yuki.scope_active && !on_screen;
        h_flex()
            .id("tab-scope")
            .group("tab-scope")
            .h_full()
            .pl_3()
            .pr_1p5()
            .gap_2()
            .text_xs()
            .cursor_pointer()
            .border_r_1()
            .border_color(theme.border)
            .when(active, |s| s.bg(theme.tab_active))
            .when(!active, |s| s.border_b_1())
            .text_color(if active {
                theme.tab_active_foreground
            } else {
                theme.tab_foreground
            })
            .hover(|s| s.text_color(theme.foreground))
            .child(
                Icon::new(IconName::Folder)
                    .xsmall()
                    .text_color(theme.muted_foreground),
            )
            .child(label)
            .child(
                div()
                    .id("close-scope")
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme.radius)
                    .text_color(theme.muted_foreground)
                    .hover(|s| s.bg(theme.secondary_hover).text_color(theme.foreground))
                    .when(!active, |s| {
                        s.invisible().group_hover("tab-scope", |s| s.visible())
                    })
                    .child(IconName::Close)
                    .on_click(cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_scope(window, cx)
                    })),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_screens(window, cx);
                this.scope_active = true;
                this.focus_active(window, cx);
                cx.notify();
            }))
    });
    // Settings / environments / import / export, open: the active tab, last.
    let screen_tab = screen.map(|label| {
        h_flex()
            .id("tab-screen")
            .h_full()
            .pl_3()
            .pr_1p5()
            .gap_2()
            .text_xs()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.tab_active)
            .text_color(theme.tab_active_foreground)
            .child(label)
            .child(
                div()
                    .id("close-screen")
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .rounded(theme.radius)
                    .text_color(theme.muted_foreground)
                    .hover(|s| s.bg(theme.secondary_hover).text_color(theme.foreground))
                    .child(IconName::Close)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_screens(window, cx);
                        this.focus_active(window, cx);
                        cx.notify();
                    })),
            )
    });
    h_flex()
        .id("tabs")
        .h(px(30.))
        .flex_none()
        .bg(theme.tab_bar)
        .track_scroll(&yuki.tabs_scroll)
        .overflow_x_scroll()
        .children(tabs.collect::<Vec<_>>())
        .children(scope)
        .children(screen_tab)
        // Filler carries the bottom rule the active tab omits.
        .child(
            div()
                .id("tabs-end")
                .flex_1()
                .h_full()
                .border_b_1()
                .border_color(theme.border)
                .drag_over::<DraggedTab>(move |s, _, _, _| s.border_l_2().border_color(drop_line))
                .on_drop(
                    cx.listener(move |this, d: &DraggedTab, _, cx| this.move_tab(d.0, last, cx)),
                ),
        )
}

impl Yuki {
    /// Drag & drop: `from` takes `to`'s place; the active tab stays active.
    fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from == to || from >= self.tabs.len() || to >= self.tabs.len() {
            return;
        }
        let active = self.tabs.get(self.active).cloned();
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active = active
            .and_then(|a| self.tabs.iter().position(|t| *t == a))
            .unwrap_or(0);
        cx.notify();
    }

    /// Closes every tab `keep` rejects (saving it first). The active tab stays
    /// active if it survives, else the right-clicked one does.
    fn close_tabs(
        &mut self,
        ix: usize,
        keep: impl Fn(usize) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let anchors = [self.active, ix].map(|i| self.tabs.get(i).cloned());
        let mut i = 0;
        let mut closed = Vec::new();
        self.tabs.retain(|t| {
            let k = keep(i);
            i += 1;
            if !k {
                t.update(cx, |e, cx| e.save(cx));
                closed.push(t.clone());
            }
            k
        });
        self.discard_blank(&closed, window, cx);
        self.active = anchors
            .iter()
            .flatten()
            .find_map(|a| self.tabs.iter().position(|t| t == a))
            .unwrap_or(0);
        self.focus_active(window, cx);
        cx.notify();
    }
}

/// Right-click menu of tab `ix`; `last` is the last tab's index.
fn menu(m: PopupMenu, this: &WeakEntity<Yuki>, ix: usize, last: usize) -> PopupMenu {
    m.item(item(this, "close", move |y, w, cx| y.close_tab(ix, w, cx)))
        .item(
            item(this, "close others", move |y, w, cx| {
                y.close_tabs(ix, |i| i == ix, w, cx)
            })
            .disabled(last == 0),
        )
        .item(
            item(this, "close to the left", move |y, w, cx| {
                y.close_tabs(ix, |i| i >= ix, w, cx)
            })
            .disabled(ix == 0),
        )
        .item(
            item(this, "close to the right", move |y, w, cx| {
                y.close_tabs(ix, |i| i <= ix, w, cx)
            })
            .disabled(ix == last),
        )
        .separator()
        .item(item(this, "close all", move |y, w, cx| {
            y.close_tabs(ix, |_| false, w, cx)
        }))
}
