//! Render of settings → theme (`theme_settings.rs`): mode, a theme per mode,
//! the themes folder, then every color of the theme in use.

use gpui_kit::component::{
    button::ButtonVariant,
    color_picker::ColorPicker,
    dialog::AlertDialog,
    h_flex,
    input::{Input, InputEvent},
    select::Select,
    v_flex, ActiveTheme as _, Sizable as _, ThemeMode, WindowExt as _,
};
use gpui_kit::{prelude::FluentBuilder as _, *};

use crate::{
    prefs::{Appearance, Prefs},
    settings_view::{choice, field},
    theme_editor::{groups, Token},
    theme_settings::{color_of, ThemeSection},
    themes::{self, Themes},
    ui,
};

fn link(id: &'static str, label: String, cx: &App) -> Stateful<Div> {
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
    fn row(&self, token: &Token, editable: bool, cx: &mut Context<Self>) -> AnyElement {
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
            .when(editable && !selected, |s| {
                s.cursor_pointer().hover(move |s| s.bg(hover_bg))
            })
            .child(swatch)
            .child(
                div()
                    .w(px(240.))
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
            .when(editable && !selected, |s| {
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

    fn actions(&self, cx: &mut Context<Self>) -> Div {
        let user = self.doc.as_ref().and_then(|d| d.path.clone());
        let duplicate = link(
            "theme-duplicate",
            if user.is_some() {
                t!("duplicate")
            } else {
                t!("duplicate to edit")
            }
            .into_owned(),
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| this.duplicate(window, cx)));
        let mut row = h_flex().gap_3().child(duplicate);
        if let Some(path) = user {
            row = row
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
                );
        }
        row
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
        let select = |s| div().w(px(240.)).child(Select::new(s).small());
        let dir = themes::dir();
        let folder = h_flex()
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
            );
        let skipped = cx.global::<Themes>().skipped.clone();
        let (red, muted) = (cx.theme().red, cx.theme().muted_foreground);
        let hint =
            t!("JSON in the format of the bundled themes; changes apply when Yuki gets focus")
                .into_owned();
        let mut body = v_flex()
            .gap_4()
            .child(field(
                t!("mode").into_owned(),
                h_flex().gap_2().children(modes),
                None,
                cx,
            ))
            .child(field(
                t!("dark theme").into_owned(),
                select(&self.dark),
                None,
                cx,
            ))
            .child(field(
                t!("light theme").into_owned(),
                select(&self.light),
                None,
                cx,
            ))
            .child(field(
                t!("theme files").into_owned(),
                v_flex()
                    .gap_1()
                    .child(folder)
                    .children(skipped.into_iter().map(|s| {
                        div()
                            .text_xs()
                            .text_color(red)
                            .child(t!("skipped: %{e}", e = s).into_owned())
                    })),
                Some(hint),
                cx,
            ));
        let Some(doc) = &self.doc else {
            return body;
        };
        let editable = doc.path.is_some();
        let title = match &self.rename {
            Some(input) => div()
                .w(px(240.))
                .child(Input::new(input).small())
                .into_any_element(),
            None => div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!(
                    "{} · {}",
                    doc.name,
                    if doc.mode == ThemeMode::Dark {
                        t!("dark")
                    } else {
                        t!("light")
                    }
                ))
                .into_any_element(),
        };
        let groups = groups(doc.theme());
        let mut colors = v_flex().gap_1();
        for (name, rows) in &groups {
            colors = colors.child(
                div()
                    .pt_2()
                    .text_xs()
                    .text_color(muted)
                    .child(t!(*name).into_owned()),
            );
            for token in rows {
                colors = colors.child(self.row(token, editable, cx));
            }
        }
        body = body
            .child(
                v_flex()
                    .gap_1()
                    .child(h_flex().gap_4().child(title).child(self.actions(cx)))
                    .when(!editable, |s| {
                        s.child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(t!("bundled themes are read-only").into_owned()),
                        )
                    })
                    .when(!self.error.is_empty(), |s| {
                        s.child(div().text_xs().text_color(red).child(self.error.clone()))
                    }),
            )
            .child(colors);
        body
    }
}
