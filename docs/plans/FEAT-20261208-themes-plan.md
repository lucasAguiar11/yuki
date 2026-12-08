---
feature_id: FEAT-20261208-themes
status: in_progress
owner: TBD
source: docs/features/FEAT-20261208-themes.md
adr: []
---

# FEAT-20261208-themes Implementation Plan

## Goal

The user picks a theme (or lets macOS pick light/dark), drops theme files in
`<data dir>/themes/`, and edits any theme's colors live from settings → theme.

## Delivery Routing

Preset: standard (brief + plan)
Routing evidence:
- No workspace/request data, no engine crate, no public contract. The new
  on-disk data (theme files, 3 prefs keys) is app-local and reuses the format
  the app already loads → no ADR.
- Every color already goes through `cx.theme()` (AGENTS rule); only
  `logo.svg`/`sleep.svg` carry fixed hex.
- One vertical slice inside `app/` → single workstream, no waves.
Cost profile: balanced

## Evidence (gpui-component 0.7.1, read 2026-12-08)

- `ThemeRegistry::load_themes_from_str` registers a `ThemeSet` JSON; it skips
  names already registered.
- `ThemeRegistry::watch_dir` + `reload()` **clear** the registry back to
  gpui's own "Default Light/Dark" + dir files, and they don't re-apply the
  active theme on later reloads → not used; Yuki keeps its own list.
- `Theme::apply_config` installs a config and switches to its mode;
  `Theme::change(mode)` loads `light_theme`/`dark_theme`. Both reset
  `font_family`/`font_size` from the config → `Prefs::apply` must run after
  every theme apply (today `main.rs` already applies prefs after
  `apply_theme`).
- `color_picker::{ColorPicker, ColorPickerState, ColorPickerEvent}` exists in
  gpui-kit (no new dependency).
- `serde_json` is built with `indexmap` (preserve_order) → editing a
  `serde_json::Value` keeps the file's key order.

## Requirements and Constraints

- REQ-001: Bundled themes Yuki Console (unchanged) + Yuki Paper (light) in
  `app/themes/yuki-console.json`; user `*.json` from `<data dir>/themes/`
  (YUKI_DATA_DIR respected). A user theme with a bundled name is ignored, so
  bundled names stay stable. gpui's own "Default Light/Dark" are never listed.
- REQ-002: Prefs `themeMode` (`system|light|dark`, default `dark`),
  `darkTheme`, `lightTheme` (names; unknown/missing → the bundled theme for
  that mode). Applying a theme re-applies the font prefs.
- REQ-003: `system` follows macOS live in every window
  (`observe_window_appearance` → re-apply).
- REQ-004: Theme files are re-read on window activation when the folder
  changed (dir + file mtimes). The active theme re-applies, and an invalid
  file is skipped with a status line message `theme file skipped: <name>`.
- REQ-005: Settings gets a `theme` section with mode chips, dark/light
  selects (each lists the themes of that mode), and the editor of the theme
  in use for the current mode.
- REQ-006: The editor lists every color in `colors`, `highlight` and
  `highlight.syntax.*.color`, grouped by prefix. Each row has a swatch that
  opens a ColorPicker, plus a hex field accepting `#rgb`, `#rrggbb` and
  `#rrggbbaa`. Each change applies live and is written 400 ms after the last
  edit, as `serde_json::Value`, keeping the other keys and their order. An
  invalid hex is not applied and shows inline.
- REQ-007: Bundled themes are read-only. `duplicate` writes
  `themes/<slug>-copy[-N].json` named `<Name> copy` and selects it. A user
  theme can be renamed (name inside the file; the file keeps its path),
  deleted (asks first, then falls back to the bundled theme for its mode) and
  revealed in Finder.
- REQ-008: The logo and the empty-response illustration take theme colors:
  the logo tile is a themed `div` holding a single-color glyph SVG tinted
  with `text_color`; `sleep.svg` becomes single-color and is tinted the same
  way.
- REQ-009: Yuki Paper: the colors that carry meaning (method/status: green,
  yellow, blue, magenta, red, cyan; muted foreground) reach ≥ 4.5:1 contrast
  on its background.
- CON-001: No hex in Rust code (AGENTS rule). Colors only in theme JSON.
- CON-002: New code goes in new files (`settings_view.rs` is 520 lines,
  `settings.rs` 450): `themes.rs` (pure model + apply),
  `theme_settings.rs` (section state), `theme_editor.rs` (pure token edits),
  `theme_editor_view.rs` (render).
- CON-003: Every new UI string goes in `t!` and in `app/locales/pt-BR.yml`.
  README and README.pt-BR are updated in the same commit.

## Traceability Matrix

| REQ | Task | Test | Status |
|---|---|---|---|
| REQ-001 | Task 1 | `themes::tests::list_*` (bundled first, user theme listed, bundled name wins, gpui defaults excluded) | covered |
| REQ-002 | Task 1, 2 | `themes::tests::pick_*` (mode × prefs × missing name fallback); smoke: font size survives switch | covered |
| REQ-003 | Task 2 | smoke: toggle macOS appearance in `system` mode | covered |
| REQ-004 | Task 1 | `themes::tests::invalid_file_skipped`; smoke: edit file outside, focus window | covered |
| REQ-005 | Task 3 | smoke | covered |
| REQ-006 | Task 4 | `theme_editor::tests::{set_color_keeps_order, rejects_bad_hex, groups}`; smoke: live edit + file on disk | covered |
| REQ-007 | Task 4 | `theme_editor::tests::copy_name_unique`; smoke: duplicate/rename/delete | covered |
| REQ-008 | Task 5 | smoke on both themes (welcome logo, empty response) | covered |
| REQ-009 | Task 5 | `themes::tests::paper_contrast` (WCAG ratio over the listed tokens) | covered |

## Decision State

Blocking decisions: none. Resolved with the user 2026-12-08: scope =
picker + files + editor; bundled = dark + light; a `system` mode.
Assumptions (reversible):
- Default mode `dark` (no visual change on update).
- Theme files reuse gpui-kit's `ThemeSet` format; no Yuki-specific schema.
- Reload on window activation instead of a file watcher (`windows::reload`
  pattern; gpui's watcher drops our bundled themes).
- The editor edits colors only; mode/radius/fonts stay as in the file.

## Tasks

Execution: single workstream, one Worker (or inline), in task order. Tasks
1→2→3→4 depend on each other; Task 5 (assets + light palette) touches no Rust
module of Tasks 1–4 except `chrome.rs`/`response.rs` and may run anywhere in
the order.

### Task 1 - Theme model and apply (`themes.rs`)

Files: `app/src/themes.rs` (new), `app/src/main.rs`, `app/src/workspace.rs` (the window activation observer, line ~150).

Steps:
- [ ] `Themes` global: the bundled `ThemeSet` (include_str) + the user dir
      parsed into `Vec<Entry { config: Rc<ThemeConfig>, path: Option<PathBuf> }>`
      (`path: None` = bundled), plus skipped files with their errors, plus a
      dir fingerprint (mtimes).
- [ ] `pick(mode_pref, appearance, dark, light) -> (ThemeMode, name)` (pure).
- [ ] `apply(cx)`: register entries, set `Theme.light_theme`/`dark_theme`,
      `Theme::change(mode)`, then `Prefs::apply` (fonts) → `refresh_windows`.
      `main.rs::apply_theme` is replaced by it.
- [ ] `reload_if_changed(cx)` called from the existing window activation
      observer; status line for skipped files.
- [ ] Tests listed in the matrix.

Verification: `cargo test -p yuki themes` green; app launches looking
unchanged (Yuki Console).

### Task 2 - Prefs and system appearance

Files: `app/src/prefs.rs`, `app/src/workspace.rs` (per-window observers, next to activation).

Steps:
- [ ] `Prefs { theme_mode, dark_theme, light_theme }` with serde defaults and
      `skip_serializing_if` (no new keys written until changed).
- [ ] Per window: `cx.observe_window_appearance` → `themes::apply` when the
      mode is `system`.

Verification: `cargo test -p yuki themes`; smoke: macOS appearance toggle
switches a running window.

### Task 3 - Settings → theme section

Files: `app/src/settings.rs` (`Section::Theme`), `app/src/settings_view.rs`
(section row + dispatch only), `app/src/theme_settings.rs` (new: chips,
two `SelectState`s rebuilt when the list changes), `app/locales/pt-BR.yml`.

Steps:
- [ ] Mode chips `system · light · dark` (same `choice` style as layout).
- [ ] Dark/light selects; choosing applies and saves prefs at once (like
      appearance).
- [ ] Buttons: `duplicate`, `rename`, `delete`, `show in Finder` (the last
      three only for user themes).

Verification: smoke: pick Yuki Paper with mode `light` → every open window recolors.

### Task 4 - Theme editor

Files: `app/src/theme_editor.rs` (new, pure), `app/src/theme_editor_view.rs`
(new), `app/src/theme_settings.rs`, `app/locales/pt-BR.yml`.

Steps:
- [ ] Pure: `tokens(&Value) -> Vec<Group { name, rows: Vec<(path, hex)> }>`,
      `set_color(&mut Value, path, hex) -> Result<(), BadHex>`,
      `copy_name(existing_files, name) -> (file, name)`.
- [ ] View: rows with swatch → ColorPicker popover + hex `Input`; on change:
      `set_color` → re-register that theme → `themes::apply` → autosave
      (400 ms, one write at a time, like `settings.rs`).
- [ ] Bundled theme shown read-only with a `duplicate to edit` action.

Verification: `cargo test -p yuki theme_editor` green; smoke: edit
`background`, window recolors live; `jq` on the file shows the new hex, other
keys in the same order.

### Task 5 - Yuki Paper and themed assets

Files: `app/themes/yuki-console.json`, `app/assets/{logo,sleep}.svg`
(+ `logo-glyph.svg` if the tile is split), `app/src/{main,chrome,response}.rs`.

Steps:
- [ ] Yuki Paper palette (all `colors`, `highlight`, `syntax` keys of Yuki
      Console, light values), method/status tokens tuned for ≥ 4.5:1.
- [ ] Logo: themed tile `div` + glyph SVG with `text_color`; `sleep.svg`
      single-color, tinted with `muted_foreground`.
- [ ] `paper_contrast` test.

Verification: `cargo test -p yuki themes::tests::paper_contrast`; smoke:
welcome + empty response on both themes.

### Task 6 - Docs

Files: `README.md`, `README.pt-BR.md`, locales.

Steps:
- [ ] README → Settings: theme section, theme files folder + format, one
      example file; same in pt-BR.
- [ ] `.agents/skills/yuki-i18n/scripts/doc-parity.sh` in sync.

Verification: `cargo test -p yuki locales_test`; doc-parity script clean.

## Validation

status: clean

| # | Check | Result | Note |
|---|---|---|---|
| V-001 | Every REQ maps to a Task | pass | |
| V-002 | Every Task has Verification | pass | |
| V-003 | No blocking decision open | pass | resolved with user 2026-12-08 |
| V-004 | Parallel write paths disjoint | n-a | single workstream |
| V-005 | Files over 250 lines not grown | pass | CON-002 puts new code in new files |
| V-006 | Traceability has no gap | pass | |
| V-007 | New libraries have doc ref | pass | none added; ColorPicker is in gpui-kit 0.7.1 |

## Final Verification

- `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test -p yuki`
- `.agents/skills/yuki-i18n/scripts/doc-parity.sh`
- Smoke (`yuki-visual-smoke`, `/tmp/yk`): every acceptance criterion in the
  brief, with screenshots of welcome, request + response, palette and settings
  → theme on both bundled themes.

## Risks

- RISK-001: Some element caches a color at creation (input placeholder,
  select list, code editor highlight) and stays stale after a live switch.
  Smoke covers it; fix at the element or document "after restart" as for
  language.
- RISK-002: A gpui-kit bump changes `ThemeConfig` keys → user files fail to
  parse (they're skipped, not lost). Check on bump.
- RISK-003: Environment dots saved as hex from the dark palette may read
  poorly on Yuki Paper; out of scope (brief non-goal).
- RISK-004: `apply_config` resets fonts; forgetting `Prefs::apply` after it
  silently drops the user's font sizes (test via smoke step).

## Review Findings

| # | Severity | Area | Finding | Decision | Status |
|---|---|---|---|---|---|
| 1 | P2 | wiring | The window activation observer lives in `workspace.rs:150`, not `windows.rs`. | Task 1/2 file lists point at `workspace.rs`. | applied |
| 2 | P1 | theme apply | gpui's `watch_dir`/`reload` would wipe the bundled themes and not re-apply the active one. | Own list + reload on activation (REQ-004). | applied |
| 3 | P2 | prefs | `apply_config` resets fonts. | `Prefs::apply` after every theme apply (Task 1, RISK-004). | applied |

## Post-execute Updates

| # | Severity | Area | Finding | Decision | Status |
|---|---|---|---|---|---|
| 1 | P2 | REQ-004 | Skipped theme files are listed under settings → theme (red), not in the status line: a window's status line is per window and the list is app-wide. | Shown where the files are managed. | applied |
| 2 | P2 | REQ-008 | Logo and empty-response art: instead of a split glyph asset, `ui::themed_svg` swaps Yuki Console's three colors in the SVG for the theme's (one cached image per theme); the README logo is untouched. | Smaller change, exact on both themes. | applied |
| 3 | P2 | size | `theme_settings.rs` split: file operations in `theme_files.rs`. | | applied |

Evidence (2026-12-08): `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings` clean; `cargo test -p yuki` 76 passed (new: `themes::tests::{list_puts_bundled_first_and_keeps_their_names, pick_falls_back_to_the_bundled_theme_of_the_mode, invalid_file_is_skipped_with_its_name, paper_meaning_colors_are_readable}`, `theme_editor::tests::{groups_follow_the_file, set_color_keeps_the_rest_and_the_order, bad_hex_changes_nothing, copy_name_is_unique}`); locales + doc-parity in sync. App on `/tmp/yk`, launched with prefs (no input): `themeMode: light` → whole window in Yuki Paper, logo inverted on the light tile, `fontSize: 15` kept; `darkTheme: Abyss` with `themes/abyss.json` (+ a broken `broken.json`) → Abyss background, broken file skipped without error.
Not exercised yet (the user was at the machine; driving it would steal focus): settings → theme section (selects, mode chips), live color edit + autosave, duplicate/rename/delete, reload on focus, `system` following a macOS appearance switch.

### 2026-12-08 · settings → theme redesign (user: "confusing, unclear")

| # | Severity | Area | Finding | Decision | Status |
|---|---|---|---|---|---|
| 4 | P1 | UX | Two selects + mode + a 100-row editor always open read as one undifferentiated form; nothing said which theme was in use or why colors couldn't be edited. | Mode with a one-line meaning; a card per theme (miniature of its colors) only for the modes in play; "colors" names the theme in use and whether it's bundled (read-only → one primary "duplicate to edit") or yours (primary "edit colors", then duplicate · rename · delete · show in Finder); the editor opens on demand; the files folder moves last. | applied |
| 5 | P2 | editor | The picker's swatch didn't follow a typed hex. | Typed hex updates the picker. | applied |

Evidence (UI driven on `/tmp/yk`): dark mode shows only dark cards; clicking Yuki OLED recolors the app at once; `system` shows both rows; duplicate → `themes/yuki-oled-copy.json` + editor open on the copy; typing `#1a2233` / `#335577` in `background` recolors live and lands in the file; rename to "Noite" updates the file and `darkTheme`; delete (confirm dialog) removes the file and falls back to Yuki Console; light mode shows Paper only; a file written while the app was in the background (`areia.json`) shows up as a card on focus; a broken file is listed in red. Not exercised: `system` following a live macOS appearance switch (would flip the user's whole desktop).
