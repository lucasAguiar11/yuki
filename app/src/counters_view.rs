//! Counters (`RequestSettings::increment`): right-click a `{{run}}` chip →
//! `+1 before each send` turns it on; the chip gets a dot and the meta line
//! shows `↑ run 010`, the value the next send goes with.

use std::rc::Rc;

use gpui_kit::component::{
    h_flex,
    menu::{PopupMenu, PopupMenuItem},
    tooltip::Tooltip,
    ActiveTheme as _,
};
use gpui_kit::*;
use yuki_mcp::resolve::counter;

use crate::{
    editor::RequestEditor,
    var_view::{Counters, GoToOrigin},
    vars::{self, Source},
};

impl RequestEditor {
    /// The chips' view of this request's counters.
    pub(crate) fn counters(&self) -> Option<Counters> {
        Some(Counters {
            names: Rc::from(self.settings.counters.as_slice()),
            editor: self.me.clone(),
        })
    }

    /// What `name` becomes on the next send; `None` when the engine leaves it
    /// alone: not defined, not a plain number, a secret (stored as
    /// ciphertext) or a system variable (not stored where it can write).
    fn next_value(&self, name: &str) -> Option<String> {
        let var = self.vars.get(name)?;
        if var.secret || var.source == Source::System {
            return None;
        }
        counter::next(&var.raw)
    }

    fn toggle_counter(&mut self, name: &str, cx: &mut Context<Self>) {
        let counters = &mut self.settings.counters;
        match counters.iter().position(|n| n == name) {
            Some(i) => {
                counters.remove(i);
            }
            None => counters.push(name.to_string()),
        }
        self.refresh_dirty(cx);
        cx.notify();
    }

    /// The chip's menu at the pointer (`at`, window coordinates).
    pub(crate) fn open_chip_menu(
        &mut self,
        name: String,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let on = self.settings.counters.contains(&name);
        let can = on || self.next_value(&name).is_some();
        let defined = self.vars.contains_key(&name);
        let secret = self.vars.get(&name).is_some_and(|v| v.secret);
        let origin = vars::origin(&name, &self.vars);
        let this = cx.entity().downgrade();
        let menu = PopupMenu::build(window, cx, move |m, _, _| {
            let label = match () {
                _ if can => t!("+1 before each send"),
                _ if !defined => t!("+1 before each send — not defined"),
                _ if secret => t!("+1 before each send — secret"),
                _ => t!("+1 before each send — not a number"),
            };
            let toggle = PopupMenuItem::new(label.into_owned())
                .checked(on)
                .disabled(!can)
                .on_click(move |_, _, cx| {
                    _ = this.update(cx, |e, cx| e.toggle_counter(&name, cx));
                });
            let m = m.item(toggle);
            match origin.clone() {
                Some(o) => m.item(
                    PopupMenuItem::new(if defined {
                        t!("open where it's defined ⌘-click").into_owned()
                    } else {
                        t!("create it ⌘-click").into_owned()
                    })
                    .on_click(move |_, window, cx| {
                        window.dispatch_action(Box::new(GoToOrigin(o.clone())), cx)
                    }),
                ),
                None => m,
            }
        });
        // Back to where the click was (the input), or no keybinding fires after.
        let back = window.focused(cx);
        menu.focus_handle(cx).focus(window, cx);
        let sub = cx.subscribe_in(
            &menu,
            window,
            move |this, _, _: &DismissEvent, window, cx| {
                this.chip_menu = None;
                if let Some(f) = &back {
                    f.focus(window, cx);
                }
                cx.notify();
            },
        );
        self.chip_menu = Some((at, menu, sub));
        cx.notify();
    }

    pub(crate) fn render_chip_menu(&self) -> Option<AnyElement> {
        let (at, menu, _) = self.chip_menu.as_ref()?;
        Some(
            deferred(
                // Up from the pointer: the chip's hover card opens below it.
                anchored()
                    .anchor(Anchor::BottomLeft)
                    .position(*at - point(px(0.), px(6.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(menu.clone()),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// `↑ run 010` per counter, in the meta line.
    pub(crate) fn render_counter_badges(&self, cx: &App) -> Vec<AnyElement> {
        let theme = cx.theme();
        let (blue, warn, faint) = (theme.blue, theme.warning, theme.muted_foreground);
        self.settings
            .counters
            .iter()
            .map(|name| {
                let next = self.next_value(name);
                let tip = match &next {
                    Some(_) => t!(
                        "%{name} goes up by one before each send; the requests after it read the new value · right-click its chip to turn it off",
                        name = name
                    ),
                    None => t!(
                        "%{name} isn't a plain number here, so it won't change · right-click its chip to turn it off",
                        name = name
                    ),
                }
                .into_owned();
                h_flex()
                    .id(SharedString::from(format!("counter-{name}")))
                    .gap_1()
                    .px_1p5()
                    .text_color(if next.is_some() { blue } else { warn })
                    .child(format!("↑ {name}"))
                    .child(
                        div()
                            .text_color(faint)
                            .child(next.unwrap_or_else(|| "?".into())),
                    )
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .into_any_element()
            })
            .collect()
    }
}
