//! Release notes in a dialog: all of them (settings → about) or only what
//! changed since the version before an update (the `what's new` chip).

use gpui_kit::base::text::TextView;
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

use crate::update::Updater;

/// git-cliff's notes, newest first, each release under `### vX.Y.Z`;
/// `release.yml` regenerates the file before building.
const LOG: &str = include_str!("../../CHANGELOG.md");

/// The notes down to (not including) version `from`; all of them if that one
/// isn't listed.
fn since<'a>(log: &'a str, from: &str) -> &'a str {
    log.find(&format!("\n### v{from}\n"))
        .map_or(log, |i| &log[..i])
}

/// The status chip: what changed since the version before this update; the
/// chip goes away.
pub fn open_whats_new(window: &mut Window, cx: &mut App) {
    let from = cx.default_global::<Updater>().updated_from.take();
    cx.refresh_windows();
    let log = from.map_or(LOG, |v| since(LOG, &v));
    open(log, window, cx);
}

/// Settings → about: every release.
pub fn open_all(window: &mut Window, cx: &mut App) {
    open(LOG, window, cx);
}

fn open(log: &'static str, window: &mut Window, cx: &mut App) {
    // The dialog's own body doesn't scroll (no definite height): cap and scroll here.
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(t!("release notes").into_owned())
            .w(px(560.))
            .child(
                div()
                    .id("changelog-scroll")
                    .max_h(px(460.))
                    .overflow_y_scroll()
                    .child(TextView::markdown("changelog", log)),
            )
    });
}

#[cfg(test)]
mod tests {
    use super::{since, LOG};

    #[test]
    fn whats_new_stops_at_the_previous_version() {
        let log = "### v0.12.0\n\n- c\n\n### v0.11.0\n\n- b\n\n### v0.1.0\n\n- a\n";
        assert_eq!(since(log, "0.11.0"), "### v0.12.0\n\n- c\n");
        assert_eq!(
            since(log, "0.1.0"),
            "### v0.12.0\n\n- c\n\n### v0.11.0\n\n- b\n"
        );
        // Not listed (older than the history kept): everything.
        assert_eq!(since(log, "0.0.9"), log);
    }

    /// `since` and the dialog's heading sizes rely on cliff.toml's template.
    #[test]
    fn changelog_lists_releases_under_h3() {
        assert!(
            LOG.starts_with("### v"),
            "regenerate with `git cliff -o CHANGELOG.md`"
        );
        assert!(LOG.contains("\n### v0.2.0\n"));
    }
}
