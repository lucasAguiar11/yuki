//! "+ from cluster": a kube context, then the ports of its services as
//! palette rows. Picking one adds it to the workspace's forwards with a free
//! local port (its own when free) and marks it ✓; the list stays open for the
//! next one. Services are cached per context until ↻ reload.

use gpui_kit::component::{
    command::CommandItem, h_flex, spinner::Spinner, ActiveTheme as _, Sizable as _,
};
use gpui_kit::*;

use crate::{
    forward::{self, is_prod, Svc},
    forwards,
    palette::{Kind, Target},
    ui,
    workspace::Yuki,
};

fn svc_item(s: &Svc, added: bool) -> CommandItem {
    let (name, port, ns) = (s.name.clone(), s.port, s.namespace.clone());
    let port_name = s.port_name.clone();
    CommandItem::new()
        .label(format!("{name} {port} {port_name}"))
        .keywords([ns.clone()])
        .child(move |_, cx| {
            let theme = cx.theme();
            let (green, muted) = (theme.green, theme.muted_foreground);
            h_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(
                    div()
                        .w(px(12.))
                        .flex_none()
                        .text_color(green)
                        .child(if added { "✓" } else { "" }),
                )
                .child(div().min_w_0().truncate().child(name.clone()))
                .child(
                    div()
                        .flex_none()
                        .text_color(muted)
                        .child(format!("{port} {port_name}")),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .flex_none()
                        .text_color(ui::faint(cx))
                        .child(ns.clone()),
                )
        })
}

impl Yuki {
    /// Read the contexts (a kubectl call, off the UI), then offer them.
    pub(crate) fn pick_cluster(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.status = t!("reading kube contexts…").into_owned().into();
        cx.notify();
        let task = forwards::contexts(cx);
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            _ = this.update_in(cx, |this, window, cx| {
                this.status = match res {
                    Ok(list) if !list.is_empty() => {
                        this.open_palette(Kind::ForwardContexts(list), window, cx);
                        "".into()
                    }
                    Ok(_) => t!("no kube contexts: kubectl config has none")
                        .into_owned()
                        .into(),
                    Err(e) => format!("kubectl: {}", e.lines().last().unwrap_or_default()).into(),
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn context_items(list: &[(String, bool)]) -> Vec<(CommandItem, Target)> {
        let mut list = list.to_vec();
        // The current one first (usually the one meant), prod ones last: ↵
        // right away never lands on prod.
        list.sort_by_key(|(name, current)| (is_prod(name), !current));
        list.into_iter()
            .map(|(name, current)| {
                let mut label = name.clone();
                if current {
                    label += &format!("  · {}", t!("current"));
                }
                if is_prod(&name) {
                    label += "  ⚠ prod";
                }
                (
                    CommandItem::new().label(label),
                    Target::ForwardContext(name),
                )
            })
            .collect()
    }

    /// The context's service ports; a note while loading (the palette is
    /// rebuilt when they arrive, `refresh_pending_palette`) or on error.
    pub(crate) fn service_items(
        &mut self,
        ctx: &str,
        cx: &mut Context<Self>,
    ) -> Vec<(CommandItem, Target)> {
        let fw = forwards::entity(cx);
        fw.update(cx, |f, cx| f.load_services(ctx, false, cx));
        let ws = self.ws.as_ref().map(|w| w.id.clone()).unwrap_or_default();
        let f = fw.read(cx);
        let reload = |label: String| {
            (
                CommandItem::new().label(label),
                Target::ForwardReload(ctx.into()),
            )
        };
        match f.services.get(ctx) {
            Some(Some(Ok(svcs))) => {
                let list = f.list(&ws).unwrap_or_default();
                svcs.iter()
                    .enumerate()
                    .map(|(ix, s)| {
                        let target = Target::ForwardSvc {
                            context: ctx.into(),
                            ix,
                        };
                        (svc_item(s, s.is_in(ctx, list)), target)
                    })
                    // Last: ↵ on the first row adds a service, not a reload.
                    .chain([reload(t!("↻ reload services").into_owned())])
                    .collect()
            }
            Some(Some(Err(e))) => {
                let text = format!("kubectl: {}", e.replace('\n', " · "));
                let item = CommandItem::new().label(text.clone()).child(move |_, cx| {
                    // Wraps: the whole reason matters (timeout, login, VPN).
                    div()
                        .w_full()
                        .text_color(cx.theme().red)
                        .child(text.clone())
                });
                vec![(item, Target::Note), reload(t!("↻ try again").into_owned())]
            }
            _ => {
                let text = t!("loading services of %{ctx}…", ctx = ctx).into_owned();
                let item = CommandItem::new().label(text.clone()).child(move |_, cx| {
                    let muted = cx.theme().muted_foreground;
                    h_flex()
                        .gap_2()
                        .child(Spinner::new().small().color(muted))
                        .child(div().text_color(muted).child(text.clone()))
                });
                vec![(item, Target::Note)]
            }
        }
    }

    /// Services arrived for the palette that waits on them: show them.
    pub(crate) fn refresh_pending_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Kind::ForwardServices(ctx)) = self
            .palette
            .as_ref()
            .filter(|p| p.pending)
            .map(|p| p.kind.clone())
        else {
            return;
        };
        let loaded = matches!(
            forwards::entity(cx).read(cx).services.get(&ctx),
            Some(Some(_))
        );
        if loaded {
            self.open_palette(Kind::ForwardServices(ctx), window, cx);
        }
    }

    /// Lines a kubectl error wraps to beyond its row's first.
    pub(crate) fn services_extra_rows(ctx: &str, cx: &App) -> usize {
        match forwards::entity(cx).read(cx).services.get(ctx) {
            // shortcut: ~60 chars a line at the palette's 560 px; overshooting only leaves room.
            Some(Some(Err(e))) => (e.len() + 9) / 60,
            _ => 0,
        }
    }

    pub(crate) fn services_pending(ctx: &str, cx: &App) -> bool {
        !matches!(
            forwards::entity(cx).read(cx).services.get(ctx),
            Some(Some(_))
        )
    }

    /// Add service `ix` of `ctx` (once), mark palette row `row`, show the panel.
    pub(crate) fn add_service(&mut self, ctx: &str, ix: usize, row: usize, cx: &mut Context<Self>) {
        let Some(ws) = self.ws.as_ref().map(|w| w.id.clone()) else {
            return;
        };
        let fw = forwards::entity(cx);
        let (svc, several, mut list, used) = {
            let f = fw.read(cx);
            let Some(Some(Ok(svcs))) = f.services.get(ctx) else {
                return;
            };
            let Some(svc) = svcs.get(ix).cloned() else {
                return;
            };
            let several = forward::ports_of(svcs, &svc) > 1;
            let list = f.list(&ws).map(<[_]>::to_vec).unwrap_or_default();
            let used: Vec<u16> = f.runs.keys().copied().collect();
            (svc, several, list, used)
        };
        if svc.is_in(ctx, &list) {
            return;
        }
        let local = forward::suggest_port(svc.port, |p| {
            used.contains(&p) || list.iter().any(|d| d.local_port == p) || forwards::listening(p)
        });
        let def = svc.forward(ctx, local, several);
        self.status = t!("added %{name} on :%{port}", name = def.name, port = local)
            .into_owned()
            .into();
        list.push(def);
        fw.update(cx, |f, cx| f.set_list(&ws, list, cx));
        if let Some(item) = self.palette.as_mut().and_then(|p| p.items.get_mut(row)) {
            *item = svc_item(&svc, true);
        }
        self.forward_panel = true;
        self.vars_panel = false;
        self.git_panel = false;
        self.toolbox = None;
        self.inbox_panel = false;
        cx.notify();
    }
}
