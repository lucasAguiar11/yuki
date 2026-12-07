//! The forward open for editing in the panel (one at a time): an input per
//! field of its kind, the kube context a select over the kubeconfig's; every
//! change goes back through `Forwards::set_list`, which stops the forward if
//! it was running (it's a different one now).

use gpui_kit::component::{
    button::ButtonVariant,
    dialog::AlertDialog,
    input::{InputEvent, InputState},
    searchable_list::SearchableVec,
    select::{SelectEvent, SelectState},
    IndexPath, WindowExt as _,
};
use gpui_kit::*;

use crate::{
    forward::{Field, PortForward, Via},
    forwards,
    workspace::Yuki,
};

pub type ContextSelect = SelectState<SearchableVec<SharedString>>;

pub struct ForwardEdit {
    pub ws: String,
    pub ix: usize,
    pub fields: &'static [Field],
    /// Every field but the context.
    pub inputs: Vec<(Field, Entity<InputState>)>,
    /// kubectl only.
    pub context: Option<Entity<ContextSelect>>,
    _subs: Vec<Subscription>,
    _contexts: Option<Task<()>>,
}

/// Row 0 is "current context" (stored as empty); a saved context the
/// kubeconfig no longer has stays listed, so opening the editor loses nothing.
fn context_items(names: &[String], chosen: &str) -> (Vec<SharedString>, usize) {
    let mut items: Vec<SharedString> = vec![t!("current context").into_owned().into()];
    items.extend(names.iter().map(|n| SharedString::from(n.clone())));
    if !chosen.is_empty() && !names.iter().any(|n| n == chosen) {
        items.push(chosen.to_string().into());
    }
    let ix = match chosen {
        "" => 0,
        c => items
            .iter()
            .skip(1)
            .position(|i| i == c)
            .map_or(0, |p| p + 1),
    };
    (items, ix)
}

fn chosen_context(select: &ContextSelect, cx: &App) -> String {
    match select.selected_index(cx).map(|ix| ix.row) {
        None | Some(0) => String::new(),
        Some(_) => select
            .selected_value()
            .map(|v| v.to_string())
            .unwrap_or_default(),
    }
}

pub fn label(f: Field) -> String {
    match f {
        Field::Name => t!("name"),
        Field::Context => t!("context"),
        Field::Namespace => t!("namespace"),
        Field::Target => t!("target"),
        Field::Host => t!("host"),
        Field::RemoteHost => t!("remote host"),
        Field::LocalPort => t!("local"),
        Field::RemotePort => t!("remote"),
    }
    .into_owned()
}

fn placeholder(f: Field) -> String {
    match f {
        Field::Name => t!("what it is"),
        Field::Context => t!("current context"),
        Field::Namespace => t!("default"),
        Field::Target => "svc/name".into(),
        Field::Host => t!("user@host or a ~/.ssh/config Host"),
        Field::RemoteHost => "localhost".into(),
        Field::LocalPort | Field::RemotePort => t!("port"),
    }
    .into_owned()
}

impl Yuki {
    fn ws_id(&self) -> Option<String> {
        self.ws.as_ref().map(|w| w.id.clone())
    }

    fn forward_list(&self, ws: &str, cx: &App) -> Option<Vec<PortForward>> {
        forwards::entity(cx).read(cx).list(ws).map(<[_]>::to_vec)
    }

    /// Open row `ix` for editing; the open one closes it.
    pub(crate) fn edit_forward(
        &mut self,
        ix: usize,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.forward_edit.as_ref().is_some_and(|e| e.ix == ix) {
            self.forward_edit = None;
            cx.notify();
            return;
        }
        let Some(ws) = self.ws_id() else {
            return;
        };
        let Some(def) = self.forward_list(&ws, cx).and_then(|l| l.get(ix).cloned()) else {
            return;
        };
        let inputs: Vec<_> = def
            .fields()
            .iter()
            .filter(|f| **f != Field::Context)
            .map(|&f| {
                let input = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(placeholder(f))
                        .default_value(def.get(f))
                });
                (f, input)
            })
            .collect();
        let mut _subs: Vec<Subscription> = inputs
            .iter()
            .map(|(_, input)| {
                cx.subscribe(input, |this, _, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Change) {
                        this.forward_input_changed(cx);
                    }
                })
            })
            .collect();
        let (mut context, mut _contexts) = (None, None);
        if def.via == Via::Kubectl {
            // The saved one right away; the kubeconfig's once kubectl answers.
            let (items, ix) = context_items(&[], &def.context);
            let select = cx.new(|cx| {
                SelectState::new(
                    SearchableVec::new(items),
                    Some(IndexPath::new(ix)),
                    window,
                    cx,
                )
                .searchable(true)
            });
            _subs.push(cx.subscribe(
                &select,
                |this, _, ev: &SelectEvent<SearchableVec<SharedString>>, cx| {
                    if let SelectEvent::Confirm(Some(_)) = ev {
                        this.forward_input_changed(cx);
                    }
                },
            ));
            let (load, sel) = (forwards::contexts(cx), select.clone());
            _contexts = Some(cx.spawn_in(window, async move |_, cx| {
                let Ok(list) = load.await else {
                    return;
                };
                let names: Vec<String> = list.into_iter().map(|(n, _)| n).collect();
                _ = cx.update(|window, cx| {
                    sel.update(cx, |s, cx| {
                        let (items, ix) = context_items(&names, &chosen_context(s, cx));
                        s.set_items(SearchableVec::new(items), window, cx);
                        s.set_selected_index(Some(IndexPath::new(ix)), window, cx);
                        cx.notify();
                    })
                });
            }));
            context = Some(select);
        }
        if focus {
            if let Some((_, first)) = inputs.first() {
                first.update(cx, |i, cx| i.focus(window, cx));
            }
        }
        self.forward_edit = Some(ForwardEdit {
            ws,
            ix,
            fields: def.fields(),
            inputs,
            context,
            _subs,
            _contexts,
        });
        cx.notify();
    }

    fn forward_input_changed(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = &self.forward_edit else {
            return;
        };
        let Some(mut list) = self.forward_list(&ed.ws, cx) else {
            return;
        };
        let Some(def) = list.get_mut(ed.ix) else {
            return;
        };
        for (field, input) in &ed.inputs {
            def.set(*field, &input.read(cx).value());
        }
        if let Some(select) = &ed.context {
            def.context = chosen_context(select.read(cx), cx);
        }
        let ws = ed.ws.clone();
        forwards::entity(cx).update(cx, |f, cx| f.set_list(&ws, list, cx));
    }

    /// A blank forward of `via`, open for editing.
    pub(crate) fn add_forward(&mut self, via: Via, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = self.ws_id() else {
            return;
        };
        let Some(mut list) = self.forward_list(&ws, cx) else {
            return;
        };
        list.push(PortForward {
            via,
            ..Default::default()
        });
        let ix = list.len() - 1;
        forwards::entity(cx).update(cx, |f, cx| f.set_list(&ws, list, cx));
        self.forward_edit = None;
        self.edit_forward(ix, true, window, cx);
    }

    /// Asks first: a forward set up by hand (context, target, ports) is work
    /// to redo.
    pub(crate) fn confirm_remove_forward(
        &mut self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(def) = self
            .ws_id()
            .and_then(|ws| self.forward_list(&ws, cx))
            .and_then(|l| l.get(ix).cloned())
        else {
            return;
        };
        let name = match def.name.as_str() {
            "" if def.complete() => def.remote(),
            "" => t!("new forward").into_owned(),
            n => n.to_string(),
        };
        let title: SharedString = t!("remove “%{name}”?", name = name).into_owned().into();
        let this = cx.entity().downgrade();
        let build = move |alert: AlertDialog, _: &mut Window, _: &mut App| {
            let this = this.clone();
            alert
                .title(title.clone())
                .description(
                    t!("it stops if it's running and leaves this workspace's list.").into_owned(),
                )
                .show_cancel(true)
                .ok_text(t!("remove").into_owned())
                .ok_variant(ButtonVariant::Danger)
                .cancel_text(t!("cancel").into_owned())
                .on_ok(move |_, _, cx| {
                    _ = this.update(cx, |this, cx| this.remove_forward(ix, cx));
                    true
                })
        };
        // The dialog gives focus back to whatever held it: the removed row's
        // input would leave the keyboard dead.
        let root = self.focus.clone();
        window.defer(cx, move |window, cx| {
            root.focus(window, cx);
            window.open_alert_dialog(cx, build);
        });
    }

    pub(crate) fn remove_forward(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(ws) = self.ws_id() else {
            return;
        };
        let Some(mut list) = self.forward_list(&ws, cx) else {
            return;
        };
        if ix < list.len() {
            list.remove(ix);
            forwards::entity(cx).update(cx, |f, cx| f.set_list(&ws, list, cx));
        }
        self.forward_edit = None;
        cx.notify();
    }
}
