---
feature_id: FEAT-20261208-themes
status: in_progress
owner: TBD
depends_on: []
impacts: [appearance, settings, theme]
adr: []
plan: docs/plans/FEAT-20261208-themes-plan.md
---

# FEAT-20261208-themes - Themes: pick, follow the system, edit colors

## Objective

Today Yuki has one dark theme compiled in (`app/themes/yuki-console.json`).
The user should be able to change the app's colors:

- pick a theme in settings (a new `theme` section next to appearance);
- follow macOS light/dark, with a light theme and a dark theme of their choice;
- bring their own theme files and edit any theme's colors inside the app.

## Scope

- Bundled themes: **Yuki Console** (today's dark theme, unchanged) and a new
  light theme with the same identity, **Yuki Paper**.
- User themes: `*.json` files in `<data dir>/themes/`, in the theme format the
  app already uses (gpui-kit `ThemeSet`: `{ name, themes: [{ name, mode,
  colors, highlight, … }] }`). Edits made outside the app apply when the window
  gets focus again (same rule as request files edited outside the app).
- Settings → theme: mode `system · light · dark`, a dark-theme
  select and a light-theme select. In `system`, the app switches when macOS does.
- Theme editor, below the selects in the same section: every color token in the theme file, grouped (interface,
  status, editor, syntax), with a swatch and color picker plus a hex field.
  Changes apply live and save 400 ms after the last edit. A bundled theme
  can't be edited directly: "duplicate" copies it to the user folder first.
  User themes can be renamed, deleted and shown in Finder.
- The logo and the empty-response illustration take their colors from the
  theme (today they are fixed hex values that only fit a dark background).

## Non-Goals

- Fonts and radius in the editor (fonts are already in appearance).
- Importing VS Code, Zed or iTerm themes.
- Per-workspace themes and a theme marketplace.
- Recoloring the environment dots that are already saved as hex.

## Acceptance Criteria

- [ ] Picking Yuki Paper in light mode recolors every open window at once, with
      no restart. The sidebar, editor, response, palettes, popovers and syntax
      colors all follow.
- [ ] In `system` mode, switching macOS appearance switches the theme while
      the app is running.
- [ ] A valid `themes/foo.json` shows up in the selects. An invalid one is
      skipped, and the status line names the file.
- [ ] Editing `background` in the editor changes the window as you edit, and
      the file on disk holds the new hex with its other keys and order kept.
- [ ] "Duplicate" on Yuki Console creates `themes/yuki-console-copy.json` and
      opens it in the editor. The bundled theme is never written.
- [ ] Font sizes and families from appearance survive a theme switch.
- [ ] The logo and the empty-response illustration are readable on both
      bundled themes.
- [ ] Method and status colors on Yuki Paper meet 4.5:1 contrast on its
      background.

## Blocking Decisions

Resolved with the user (2026-12-08): scope = picker + theme files + in-app
editor; bundled = dark + new light; a `system` mode that follows macOS.

## Assumptions

- The default mode stays `dark` with Yuki Console, so an update doesn't
  change anyone's look; `system` is opt-in.
- Theme files use the format the app already loads, not a new schema. A
  gpui-kit bump that changes it becomes a migration task then.
- Themes are app preferences (data dir), never part of a workspace or its git.

## Impact

- Allowed write paths: `app/themes/*.json`, `app/assets/{logo,sleep}.svg` (+ new
  glyph asset), `app/src/{themes,theme_settings,theme_editor,theme_editor_view,prefs,main,windows,workspace,settings,settings_view,chrome,response}.rs`,
  `app/locales/pt-BR.yml`, `README.md`, `README.pt-BR.md`, `AGENTS.md` (layout
  line, proposed), this brief, its plan, `docs/features.md`.
