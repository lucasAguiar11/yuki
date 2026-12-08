#[macro_use]
extern crate rust_i18n;

// UI copy is English in code; `t!("text")` looks it up in `locales/<lang>.yml`
// and falls back to the English text itself when there's no translation.
i18n!("locales", fallback = "en");

mod about;
mod auth;
mod auth_form;
mod backend;
mod binary;
mod body;
mod capture;
mod capture_view;
mod changelog;
mod chrome;
mod client_cert;
mod clip_curl;
mod complete;
mod complete_view;
mod counters_view;
mod csv;
mod curl;
mod document;
mod draft;
mod editor;
mod env_screen;
mod env_view;
mod envs;
mod export_folders;
mod export_view;
mod focus_folder;
mod forward;
mod forward_edit;
mod forward_panel;
mod forward_pick;
mod forwards;
mod git;
mod git_changes;
mod git_ops;
mod git_panel;
mod history;
mod import_dest;
mod import_render;
mod import_view;
mod inbox;
mod inbox_actions;
mod inbox_detail;
mod inbox_panel;
mod inbox_tunnel;
mod items;
mod kv;
mod llm;
mod load_log;
mod mcp;
mod mcp_forwards;
mod mcp_inbox;
mod mcp_repo;
mod mcp_tools;
mod mcp_view;
mod moving;
mod notes;
mod oauth;
mod palette;
mod params;
mod past;
mod paste_curl;
#[cfg(target_os = "macos")]
mod pdf;
mod prefs;
mod query;
mod rename;
mod req_diff;
mod req_settings;
mod response;
mod scope_view;
mod scopes;
mod secrets;
mod sent;
mod session;
mod settings;
mod settings_general;
mod settings_view;
mod sidebar;
mod status_panels;
mod tab_open;
mod table;
mod tabs;
mod toolbox;
mod toolbox_panel;
mod transfer;
mod transfer_ui;
mod tree;
mod ui;
mod update;
mod var_rename;
mod var_view;
mod variation;
mod vars;
mod vars_panel;
mod windows;
mod workspace;
mod ws_folder;
mod xml;

use std::rc::Rc;

use gpui_kit::component::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::*;

actions!(
    yuki,
    [
        ToggleSidebar,
        Save,
        Send,
        CloseTab,
        NextTab,
        PrevTab,
        OpenRequests,
        OpenCommands,
        OpenWorkspaces,
        ImportVoleeo,
        ToggleEditor,
        ToggleResponse,
        ToggleVars,
        ToggleGit,
        ToggleToolbox,
        ToggleInbox,
        ToggleForwards,
        OpenEnvs,
        CloseEnvs,
        OpenSettings,
        CloseSettings,
        Quit,
        FocusNext,
        FocusPrev,
        CompleteNext,
        CompletePrev,
        CompleteAccept,
        CompleteDismiss,
        CompleteOpen,
        NewRequest,
        NewFolder,
        RenameItem,
        DuplicateItem,
        MoveItem,
        DeleteItem,
        CopyAsCurl,
        CopyForLlm,
        ToggleLayout,
        CaptureField,
        CopySelector,
        CancelRename,
        OpenAbout,
        OpenMcp,
        CheckUpdates,
        InstallUpdate,
        OpenFolder,
        ReportBug,
        ImportCollection,
        ExportWorkspace,
        CloseTransfer,
        OpenWorkspaceInWindow
    ]
);

const THEME: &str = include_str!("../themes/yuki-console.json");

fn apply_theme(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    if let Err(e) = registry.load_themes_from_str(THEME) {
        eprintln!("[theme] {e}");
        return;
    }
    if let Some(config) = registry.themes().get("Yuki Console").map(Rc::clone) {
        Theme::global_mut(cx).apply_config(&config);
    }
    Theme::change(ThemeMode::Dark, None, cx);
}

fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-b", ToggleSidebar, None),
        KeyBinding::new("cmd-e", ToggleEditor, None),
        KeyBinding::new("cmd-j", ToggleResponse, None),
        KeyBinding::new("cmd-shift-e", ToggleVars, None),
        KeyBinding::new("cmd-shift-g", ToggleGit, None),
        KeyBinding::new("cmd-shift-t", ToggleToolbox, None),
        KeyBinding::new("cmd-shift-i", ToggleInbox, None),
        KeyBinding::new("cmd-shift-f", ToggleForwards, None),
        KeyBinding::new("cmd-alt-e", OpenEnvs, None),
        KeyBinding::new("cmd-alt-l", ToggleLayout, None),
        KeyBinding::new("escape", CloseEnvs, Some("EnvScreen")),
        // ⌘, on macOS, ctrl-, elsewhere.
        KeyBinding::new("secondary-,", OpenSettings, None),
        KeyBinding::new("escape", CloseSettings, Some("SettingsScreen")),
        KeyBinding::new("escape", CloseTransfer, Some("Transfer")),
        KeyBinding::new("cmd-s", Save, None),
        KeyBinding::new("cmd-enter", Send, None),
        KeyBinding::new("cmd-shift-c", CopyAsCurl, None),
        // The response body is a read-only editor: ⌥↵ turns the field under
        // its caret into a variable (`capture_view`).
        KeyBinding::new("alt-enter", CaptureField, Some("ResponseBody")),
        // Inputs bind cmd-enter themselves (newline + PressEnter); same-context
        // bindings registered later win, so this makes ⌘↵ send from any field.
        KeyBinding::new("cmd-enter", Send, Some("Input")),
        KeyBinding::new("cmd-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new("cmd-p", OpenRequests, None),
        KeyBinding::new("cmd-shift-p", OpenCommands, None),
        KeyBinding::new("cmd-o", OpenWorkspaces, None),
        KeyBinding::new("cmd-shift-o", OpenWorkspaceInWindow, None),
        KeyBinding::new("cmd-q", Quit, None),
        // Single-line inputs propagate tab, so it walks the table cells.
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrev, None),
        // Same depth as the Input's own keys, registered later: these win
        // while the variable popup is open (see `complete.rs`).
        KeyBinding::new("down", CompleteNext, Some("VarComplete > Input")),
        KeyBinding::new("up", CompletePrev, Some("VarComplete > Input")),
        KeyBinding::new("enter", CompleteAccept, Some("VarComplete > Input")),
        KeyBinding::new("tab", CompleteAccept, Some("VarComplete > Input")),
        KeyBinding::new("escape", CompleteDismiss, Some("VarComplete > Input")),
        // ⌘space never reaches the app: macOS hands it to Spotlight.
        KeyBinding::new("ctrl-space", CompleteOpen, Some("Input")),
        KeyBinding::new("cmd-n", NewRequest, None),
        KeyBinding::new("cmd-shift-n", NewFolder, None),
        // Same trick as the popup keys: beats the Input's own escape.
        KeyBinding::new("escape", CancelRename, Some("Rename > Input")),
        // Clicking a folder focuses its tab; the handler ignores ↵ from fields inside it.
        KeyBinding::new("enter", RenameItem, Some("ScopeTab")),
    ]);
    // Every window flushes, wherever ⌘Q came from.
    cx.on_action(|_: &Quit, cx| windows::quit(cx));
    // Response below ⇄ beside the request; saved like any other pref.
    cx.on_action(|_: &ToggleLayout, cx| {
        let on = !cx.global::<prefs::Prefs>().response_beside;
        let prefs = prefs::Prefs::set_response_beside(on, cx);
        cx.background_spawn(async move {
            if let Err(e) = prefs.save() {
                eprintln!("[prefs] {e}");
            }
        })
        .detach();
    });
    // `sw_vers` runs on click, not on every render of the about screen.
    cx.on_action(|_: &ReportBug, cx| cx.open_url(&about::bug_url()));
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            forwards::stop_all(cx);
            cx.quit();
        }
    })
    .detach();
}

/// gpui-component ships the GraphQL grammar with an empty highlight query;
/// give it ours (`graphql.scm`) so query bodies get colors.
fn register_graphql() {
    let registry = gpui_kit::component::highlighter::LanguageRegistry::singleton();
    if let Some(mut config) = registry.language("graphql") {
        config.highlights = include_str!("graphql.scm").into();
        registry.register("graphql", &config);
    }
}

gpui_kit::assets::icon_assets!(
    ExtraIcons,
    [
        LocateFixed,
        Download,
        PawPrint,
        Bot,
        ListChevronsDownUp,
        ListChevronsUpDown,
        SquarePen,
        Variable,
        GitBranch,
        Wrench,
        Webhook,
        Cable
    ]
);

/// The kit's default icon bundle plus the few catalog icons Yuki uses beyond
/// it (`AllAssets` would embed the whole 7 MB catalog).
struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<std::borrow::Cow<'static, [u8]>>> {
        let own: &'static [u8] = match path {
            "logo.svg" => include_bytes!("../assets/logo.svg"),
            "sleep.svg" => include_bytes!("../assets/sleep.svg"),
            _ => &[],
        };
        if !own.is_empty() {
            return Ok(Some(own.into()));
        }
        match ExtraIcons.load(path)? {
            Some(svg) => Ok(Some(svg)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut all = gpui_kit::assets::Assets.list(path)?;
        all.extend(ExtraIcons.list(path)?);
        Ok(all)
    }
}

/// Dock icon for `cargo run`, which has no bundle to take it from. Never over
/// a bundle's: it would hide the dark/tinted variants of `Yuki.icon`.
#[cfg(target_os = "macos")]
fn set_dock_icon() {
    use objc2::AllocAnyThread as _;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{MainThreadMarker, NSData, NSString};
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(include_bytes!("../assets/icon.png"));
    let app = NSApplication::sharedApplication(mtm);
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: main thread, valid image; AppKit retains it.
        unsafe { app.setApplicationIconImage(Some(&image)) };
    }
    // Debug builds wear a "dev" badge, so they can't be mistaken for the
    // installed app in the Dock or ⌘⇥.
    if cfg!(debug_assertions) {
        app.dockTile()
            .setBadgeLabel(Some(&NSString::from_str("dev")));
    }
}

fn main() {
    // `yuki mcp`: the stdio bridge an MCP client launches; no window.
    #[cfg(unix)]
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        if let Err(e) = mcp::bridge() {
            eprintln!("yuki mcp: {e}");
            std::process::exit(1);
        }
        return;
    }
    let (notify, agent_edits) = mcp::changes();
    let backend = match backend::Backend::open(notify) {
        Ok(b) => b,
        Err(e) => {
            eprintln!(
                "yuki: failed to open data dir {}: {e}",
                backend::data_dir().display()
            );
            std::process::exit(1);
        }
    };
    let clients = mcp::start(&backend);
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        gpui_kit::init(cx);
        apply_theme(cx);
        prefs::Prefs::init(cx);
        cx.set_global(update::Updater::default());
        bind_keys(cx);
        register_graphql();
        #[cfg(target_os = "macos")]
        if update::bundle().is_none() {
            set_dock_icon();
        }
        update::watch(backend.clone(), cx);
        let bounds = session::Session::init(cx);
        mcp_tools::install(backend.clone(), cx);
        windows::init(backend, agent_edits, clients, cx);
        windows::open(None, bounds, cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod locales_test;
