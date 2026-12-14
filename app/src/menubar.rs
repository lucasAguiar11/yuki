//! Menu bar item, always shown while the app runs: the port forwards (click
//! one to stop it) and each window's webhook inbox (click to copy its URL; the
//! last arrival below). Closing the last window keeps the app running here,
//! so this is how you get back (or quit).
//! AppKit calls `pick:` on the main thread outside any gpui update; the tag
//! goes through a channel to a gpui task, which acts on it. What the menu
//! lists: `menubar_menu.rs`.

use std::sync::OnceLock;

use block2::RcBlock;
use gpui_kit::*;
use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
    sel, AllocAnyThread, MainThreadOnly,
};
use objc2_app_kit::{
    NSColor, NSCompositingOperation, NSControlStateValueOn, NSImage, NSMenu, NSMenuItem,
    NSRectFillUsingOperation, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{MainThreadMarker, NSData, NSObject, NSRect, NSSize, NSString};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    forwards,
    menubar_menu::{self, Alert, Line, Names},
    windows,
};

struct Bar {
    item: Retained<NSStatusItem>,
    /// The template cat; `tinted` copies it in color for an alert.
    image: Option<Retained<NSImage>>,
    /// Menu items keep their target weakly.
    target: Retained<Target>,
    /// What the menu shows; a pick's tag is its index.
    lines: Vec<Line>,
}

impl Global for Bar {}

static PICKS: OnceLock<UnboundedSender<isize>> = OnceLock::new();

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "YukiMenuBarTarget"]
    struct Target;

    impl Target {
        #[unsafe(method(pick:))]
        fn pick(&self, sender: &NSMenuItem) {
            if let Some(tx) = PICKS.get() {
                _ = tx.send(sender.tag());
            }
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }
}

fn ns(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

/// After `windows::open`: watches the forwards; each window is watched by
/// `watch`.
pub fn init(cx: &mut App) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    // menubar.svg rendered at 32 px = 16 pt; template, so AppKit tints it for
    // a light or dark menu bar.
    let data = NSData::with_bytes(include_bytes!("../assets/menubar.png"));
    let image = NSImage::initWithData(NSImage::alloc(), &data);
    if let (Some(button), Some(image)) = (item.button(mtm), &image) {
        image.setSize(NSSize::new(16., 16.));
        image.setTemplate(true);
        image.setAccessibilityDescription(Some(&ns("Yuki")));
        button.setImage(Some(image));
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    _ = PICKS.set(tx);
    cx.spawn(async move |cx| {
        while let Some(tag) = rx.recv().await {
            cx.update(|cx| {
                let line = cx.global::<Bar>().lines.get(tag as usize).cloned();
                if let Some(line) = line {
                    menubar_menu::pick(line, cx);
                }
            });
        }
    })
    .detach();
    cx.set_global(Bar {
        item,
        image,
        target: Target::new(mtm),
        lines: vec![],
    });
    cx.set_global(Names::default());
    cx.set_global(crate::pins::Results::default());
    cx.observe(&forwards::entity(cx), |_, cx| refresh(cx))
        .detach();
    // Every workspace's saved forwards, startable from here without a window.
    let backend = windows::backend(cx);
    let read = cx.background_spawn(async move { backend.workspaces() });
    cx.spawn(async move |cx| {
        let all = read.await;
        cx.update(|cx| {
            forwards::entity(cx).update(cx, |f, cx| all.iter().for_each(|w| f.load(&w.id, cx)));
            cx.global_mut::<Names>().0 = all.into_iter().map(|w| (w.id, w.name)).collect();
            refresh(cx);
        });
    })
    .detach();
    for (_, y) in windows::roots(cx) {
        watch(&y, cx);
    }
    refresh(cx);
}

/// A new window's inbox shows up here.
pub fn watch<T: 'static>(root: &Entity<T>, cx: &mut App) {
    cx.observe(root, |_, cx| refresh(cx)).detach();
}

/// Rebuild the menu when what it shows changed.
pub fn refresh(cx: &mut App) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if !cx.has_global::<Bar>() {
        return;
    }
    let lines = menubar_menu::lines(cx);
    if cx.global::<Bar>().lines == lines {
        return;
    }
    // The cat turns red/orange while a forward fails or keeps dropping.
    let tint = match menubar_menu::alert(cx) {
        Some(Alert::Failing) => Some(NSColor::systemRedColor()),
        Some(Alert::Retrying) => Some(NSColor::systemOrangeColor()),
        None => None,
    };
    let bar = cx.global_mut::<Bar>();
    if let (Some(button), Some(image)) = (bar.item.button(mtm), &bar.image) {
        let shown = tint.map_or_else(|| image.clone(), |c| tinted(image, c));
        button.setImage(Some(&shown));
    }
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    for (i, line) in lines.iter().enumerate() {
        let item = match line {
            Line::Sep => NSMenuItem::separatorItem(mtm),
            Line::Label(title) => {
                let item = menu_item(title, mtm);
                item.setEnabled(false);
                item
            }
            Line::Item { title, on, tip, .. } => {
                let item = menu_item(title, mtm);
                let target: &AnyObject = bar.target.as_ref();
                // SAFETY: `pick:` is defined on `Target`, kept alive in `Bar`.
                unsafe {
                    item.setAction(Some(sel!(pick:)));
                    item.setTarget(Some(target));
                }
                item.setTag(i as isize);
                if *on {
                    item.setState(NSControlStateValueOn);
                }
                if !tip.is_empty() {
                    item.setToolTip(Some(&ns(tip)));
                }
                item
            }
        };
        menu.addItem(&item);
    }
    bar.item.setMenu(Some(&menu));
    bar.lines = lines;
}

/// `image` filled with `color` where it's drawn. `contentTintColor` doesn't
/// reach a menu bar icon (it came out black), so this copy isn't a template.
fn tinted(image: &Retained<NSImage>, color: Retained<NSColor>) -> Retained<NSImage> {
    let src = image.clone();
    let draw = RcBlock::new(move |rect: NSRect| {
        src.drawInRect(rect);
        color.set();
        NSRectFillUsingOperation(rect, NSCompositingOperation::SourceAtop);
        Bool::YES
    });
    let out = NSImage::imageWithSize_flipped_drawingHandler(image.size(), false, &draw);
    out.setAccessibilityDescription(Some(&ns("Yuki")));
    out
}

fn menu_item(title: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    // SAFETY: no action yet; an empty key equivalent.
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &ns(title),
            None,
            &ns(""),
        )
    }
}
