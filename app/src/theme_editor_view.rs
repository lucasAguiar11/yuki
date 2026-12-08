//! Render of settings → theme (`theme_settings.rs`): the mode, a card per
//! theme of each mode in play, the colors of the theme in use (the editor
//! opens on demand), and the user's themes folder last.

use gpui_kit::component::{
    button::{Button, ButtonVariant, ButtonVariants as _},
    color_picker::ColorPicker,
    dialog::AlertDialog,
    h_flex,
    input::{Input, InputEvent},
    slider::Slider,
    v_flex, ActiveTheme as _, Sizable as _, ThemeMode, WindowExt as _,
};
use gpui_kit::{prelude::FluentBuilder as _, *};

use crate::{
    prefs::{Appearance, Prefs},
    settings_view::{choice, field},
    theme_editor::{groups, Token},
    theme_settings::{color_of, ThemeSection},
    themes::{self, Entry, Themes},
    ui,
};

fn link(id: impl Into<ElementId>, label: String, cx: &App) -> Stateful<Div> {
    let (fg, muted) = (cx.theme().foreground, cx.theme().muted_foreground);
    div()
        .id(id)
        .text_xs()
        .cursor_pointer()
        .text_color(muted)
        .hover(move |s| s.text_color(fg))
        .child(label)
}

impl ThemeSection {
    /// A miniature of the theme: sidebar, two lines of text, its accent.
    fn card(
        &self,
        e: &Entry,
        mode: ThemeMode,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &e.config.colors;
        let pick = |v: &Option<SharedString>| v.as_deref().and_then(color_of);
        let bg = pick(&c.background).unwrap_or_default();
        let fg = pick(&c.foreground).unwrap_or_default();
        let side = pick(&c.sidebar).unwrap_or(bg);
        let accent = pick(&c.primary).unwrap_or(fg);
        let edge = pick(&c.border).unwrap_or(fg.opacity(0.2));
        let (ring, text, muted) = {
            let t = cx.theme();
            (t.ring, t.foreground, t.muted_foreground)
        };
        let bar = |w: f32, color: Hsla| div().w(px(w)).h(px(4.)).rounded_full().bg(color);
        let name = e.config.name.clone();
        v_flex()
            .id(SharedString::from(format!("theme-card-{name}")))
            .w(px(150.))
            .gap_1()
            .cursor_pointer()
            .child(
                h_flex()
                    .h(px(66.))
                    .rounded_md()
                    .overflow_hidden()
                    .bg(bg)
                    .map(|s| {
                        if selected {
                            s.border_2().border_color(ring)
                        } else {
                            s.border_1().border_color(edge)
                        }
                    })
                    .child(
                        div()
                            .w(px(34.))
                            .h_full()
                            .bg(side)
                            .border_r_1()
                            .border_color(edge),
                    )
                    .child(
                        v_flex()
                            .p_2()
                            .gap_1p5()
                            .child(bar(64., fg))
                            .child(bar(44., fg.opacity(0.45)))
                            .child(bar(28., accent)),
                    ),
            )
            .child(
                h_flex()
                    .gap_1()
                    .text_xs()
                    .child(
                        div()
                            .text_color(if selected { text } else { muted })
                            .child(name.clone()),
                    )
                    .when(e.path.is_some(), |s| {
                        s.child(
                            div()
                                .text_color(ui::faint(cx))
                                .child(t!("· yours").into_owned()),
                        )
                    }),
            )
            .on_click(
                cx.listener(move |this, _, _, cx| this.set_theme(mode, Some(name.to_string()), cx)),
            )
            .into_any_element()
    }

    fn cards(&self, mode: ThemeMode, cx: &mut Context<Self>) -> Div {
        let prefs = cx.global::<Prefs>();
        let wanted = match mode {
            ThemeMode::Dark => prefs.dark_theme.clone(),
            ThemeMode::Light => prefs.light_theme.clone(),
        };
        let list = cx.global::<Themes>().list.clone();
        let current = themes::pick(&list, mode, wanted.as_deref()).map(|e| e.config.name.clone());
        let cards: Vec<_> = list
            .iter()
            .filter(|e| e.config.mode == mode)
            .map(|e| self.card(e, mode, Some(&e.config.name) == current.as_ref(), cx))
            .collect();
        h_flex().flex_wrap().gap_3().children(cards)
    }

    fn row(&self, token: &Token, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.selected.as_ref() == Some(&token.path);
        let (fg, border, active_bg, hover_bg) = {
            let t = cx.theme();
            (t.foreground, t.border, t.list_active, t.list_hover)
        };
        let faint = ui::faint(cx);
        let swatch = div()
            .size(px(14.))
            .flex_none()
            .rounded_sm()
            .border_1()
            .border_color(border)
            .when_some(color_of(&token.hex), |s, c| s.bg(c));
        let (path, hex) = (token.path.clone(), token.hex.clone());
        h_flex()
            .id(SharedString::from(format!("tok-{}", token.path.join("."))))
            .h(px(26.))
            .px_2()
            .gap_3()
            .rounded_sm()
            .when(selected, |s| s.bg(active_bg))
            .when(!selected, |s| {
                s.cursor_pointer().hover(move |s| s.bg(hover_bg))
            })
            .child(swatch)
            .child(
                div()
                    .w(px(220.))
                    .truncate()
                    .text_color(fg)
                    .child(token.label()),
            )
            .map(|s| {
                if selected {
                    s.child(div().w(px(130.)).child(Input::new(&self.hex).small()))
                        .child(ColorPicker::new(&self.picker).small())
                } else {
                    s.child(div().text_color(faint).child(token.hex.clone()))
                }
            })
            .when(!selected, |s| {
                s.on_click(cx.listener(move |this, _, window, cx| {
                    this.select_row(path.clone(), &hex, window, cx)
                }))
            })
            .into_any_element()
    }

    fn confirm_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.doc.as_ref().map(|d| d.name.clone()) else {
            return;
        };
        let this = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert: AlertDialog, _, _| {
            let this = this.clone();
            alert
                .title(t!("delete theme %{name}?", name = name).into_owned())
                .show_cancel(true)
                .ok_text(t!("delete").to_string())
                .ok_variant(ButtonVariant::Danger)
                .cancel_text(t!("cancel").to_string())
                .on_ok(move |_, window, cx| {
                    _ = this.update(cx, |s, cx| s.delete(window, cx));
                    true
                })
        });
    }

    pub fn start_rename_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_rename(window, cx);
        if let Some(input) = self.rename.clone() {
            cx.subscribe_in(
                &input,
                window,
                |this, _, ev: &InputEvent, window, cx| match ev {
                    InputEvent::PressEnter { .. } | InputEvent::Blur => {
                        this.finish_rename(window, cx)
                    }
                    _ => {}
                },
            )
            .detach();
        }
    }

    /// The theme in use: what it is, what can be done with it, its colors
    /// when the editor is open.
    fn colors(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let doc = self.doc.as_ref()?;
        let (muted, red) = (cx.theme().muted_foreground, cx.theme().red);
        let faint = ui::faint(cx);
        let user = doc.path.clone();
        let name: AnyElement = match &self.rename {
            Some(input) => div()
                .w(px(220.))
                .child(Input::new(input).small())
                .into_any_element(),
            None => div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(doc.name.clone())
                .into_any_element(),
        };
        let what = if user.is_some() {
            t!("your theme")
        } else {
            t!("comes with the app · read-only")
        };
        let head = h_flex()
            .gap_2()
            .child(name)
            .child(div().text_xs().text_color(faint).child(what.into_owned()));
        let actions = match user {
            None => h_flex().child(
                Button::new("theme-duplicate")
                    .small()
                    .primary()
                    .label(t!("duplicate to edit").into_owned())
                    .on_click(cx.listener(|this, _, window, cx| this.duplicate(window, cx))),
            ),
            Some(path) => h_flex()
                .gap_3()
                .child(
                    Button::new("theme-edit")
                        .small()
                        .when(!self.editing, |b| b.primary())
                        .label(
                            if self.editing {
                                t!("close editor")
                            } else {
                                t!("edit colors")
                            }
                            .into_owned(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editing = !this.editing;
                            this.selected = None;
                            cx.notify();
                        })),
                )
                .child(
                    link("theme-duplicate", t!("duplicate").into_owned(), cx)
                        .on_click(cx.listener(|this, _, window, cx| this.duplicate(window, cx))),
                )
                .child(
                    link("theme-rename", t!("rename").into_owned(), cx).on_click(
                        cx.listener(|this, _, window, cx| this.start_rename_input(window, cx)),
                    ),
                )
                .child(
                    link("theme-delete", t!("delete").into_owned(), cx).on_click(
                        cx.listener(|this, _, window, cx| this.confirm_delete(window, cx)),
                    ),
                )
                .child(
                    link("theme-reveal", t!("show in Finder").into_owned(), cx)
                        .on_click(move |_, _, cx| cx.reveal_path(&path)),
                ),
        };
        let mut body = v_flex()
            .gap_2()
            .child(head)
            .child(actions)
            .when(!self.error.is_empty(), |s| {
                s.child(div().text_xs().text_color(red).child(self.error.clone()))
            });
        if self.editing && doc.path.is_some() {
            body =
                body.child(div().text_xs().text_color(faint).child(
                    t!("click a color to change it; the app follows as you type").into_owned(),
                ));
            for (group, rows) in groups(doc.theme()) {
                body = body.child(
                    div()
                        .pt_2()
                        .text_xs()
                        .text_color(muted)
                        .child(t!(group).into_owned()),
                );
                for token in &rows {
                    body = body.child(self.row(token, cx));
                }
            }
        }
        Some(field(t!("colors").into_owned(), body, None, cx).into_any_element())
    }
}

impl Render for ThemeSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.doc.as_ref().map(|d| &d.name) != Some(cx.theme().theme_name()) {
            self.sync(window, cx);
        }
        let mode = cx.global::<Prefs>().theme_mode;
        let modes = [
            (Appearance::System, "theme-system", t!("system")),
            (Appearance::Light, "theme-light", t!("light")),
            (Appearance::Dark, "theme-dark", t!("dark")),
        ]
        .map(|(m, id, label)| {
            choice(id, label.into_owned(), mode == m, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.set_mode(m, cx)))
        });
        let mode_hint = match mode {
            Appearance::System => t!("follows macOS light/dark"),
            Appearance::Light => t!("always the light theme"),
            Appearance::Dark => t!("always the dark theme"),
        }
        .into_owned();
        let dir = themes::dir();
        let red = cx.theme().red;
        let skipped = cx.global::<Themes>().skipped.clone();
        let folder = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        div()
                            .text_color(ui::faint(cx))
                            .child(dir.display().to_string()),
                    )
                    .child(
                        link("theme-folder", t!("show in Finder").into_owned(), cx).on_click(
                            move |_, _, cx| {
                                _ = std::fs::create_dir_all(&dir);
                                cx.reveal_path(&dir);
                            },
                        ),
                    ),
            )
            .children(skipped.into_iter().map(|s| {
                div()
                    .text_xs()
                    .text_color(red)
                    .child(t!("skipped: %{e}", e = s).into_owned())
            }));
        let hint =
            t!("JSON in the format of the bundled themes; changes apply when Yuki gets focus")
                .into_owned();
        let mut body = v_flex().gap_5().child(field(
            t!("mode").into_owned(),
            h_flex().gap_2().children(modes),
            Some(mode_hint),
            cx,
        ));
        if mode != Appearance::Light {
            let cards = self.cards(ThemeMode::Dark, cx);
            body = body.child(field(t!("dark theme").into_owned(), cards, None, cx));
        }
        if mode != Appearance::Dark {
            let cards = self.cards(ThemeMode::Light, cx);
            body = body.child(field(t!("light theme").into_owned(), cards, None, cx));
        }
        let glass = match cx.global::<Prefs>().glass {
            Some(pct) => format!("{pct}%"),
            None => t!("off").into_owned(),
        };
        body.child(field(
            t!("glass").into_owned(),
            h_flex()
                .gap_3()
                .child(Slider::new(&self.glass).w(px(240.)))
                .child(
                    div()
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(glass),
                ),
            Some(t!("the blurred desktop shows through the window, under any theme").into_owned()),
            cx,
        ))
        .children(self.colors(cx))
        .child(field(
            t!("theme files").into_owned(),
            folder,
            Some(hint),
            cx,
        ))
    }
}
