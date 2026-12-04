---
feature_id: FEAT-20261204-webhook-inbox
status: done
owner: TBD
source: docs/features/FEAT-20261204-webhook-inbox.md
adr: []
---

# FEAT-20261204-webhook-inbox Implementation Plan

## Goal

A right panel that listens on a local port, optionally exposes it through a
user-configurable tunnel command, and lists the requests received.

## Delivery Routing

Preset: standard
Routing evidence:
- New behavior, but nothing persisted except one pref line; no public contract, auth or migration → no ADR, not `full`.
- The UI depends on the engine type (`Received`) → one vertical slice, sequential tasks, no waves.
- No existing ADR covers inbound listeners or external commands (scanned `docs/adr/` frontmatter).
Cost profile: balanced
Freeze point: after focused verification and one post-execution review bundle

## Requirements and Constraints

- REQ-001: `yuki_inbox::listen()` binds `127.0.0.1:0`, answers every request `200` empty, and delivers `Received { method, target, headers, body, truncated, at }` over a channel. Dropping the handle stops accepting.
- REQ-002: A body over 1 MB is delivered as its first 1 MB with `truncated = true`; the caller still gets `200`.
- REQ-003: `yuki_inbox::tunnel` runs the command (`{port}` replaced) and reports the public URL, or the error / exit. Dropping the handle kills the process itself, not only a shell around it.
- REQ-004: `tunnel::public_url(line)` finds the URL in a line of real tunnel output (localhost.run, cloudflared, ngrok) and ignores banner links.
- REQ-005: Panel: `▸ listen` / `■ stop`, local URL and public URL (click copies), `▸ public url`, list newest first capped at 200, detail with headers and body (JSON indented), tunnel error shown.
- REQ-006: Listening state lives on `Yuki`, not on the panel: toggling the panel keeps it; a status-line chip shows the count while listening; closing the window or quitting stops listener and tunnel.
- REQ-007: `Prefs::tunnel_command` (`settings.yaml`, `tunnelCommand`), edited in settings → general; empty = default.
- REQ-008: Copy in English via `t!`, every key in `app/locales/pt-BR.yml`; README section in both languages; AGENTS.md layout lines.
- CON-001: `crates/yuki-inbox` has no gpui. No dependency outside the lockfile: `hyper` (`server`, `http1`), `hyper-util`, `http-body-util`, `tokio` — all MIT.
- CON-002: The listener binds loopback only; the only way in from outside is the tunnel the user started.
- CON-003: The tunnel command comes only from `settings.yaml`. Never from workspace files (a cloned workspace must not be able to run a command).
- CON-004: Colors via `cx.theme()`; data in `mono_font_family`; new `app/src` files ≤ 250 lines; don't grow `workspace.rs` beyond the wiring lines.

## Traceability Matrix

| REQ | Task | Test | Status |
|---|---|---|---|
| REQ-001 | Task 1 | `yuki-inbox listen::tests::receives_and_answers_200` (real socket, reqwest/raw TCP client) | planned |
| REQ-002 | Task 1 | `yuki-inbox listen::tests::cuts_body_over_limit` | planned |
| REQ-003 | Task 1 | `yuki-inbox tunnel::tests::{reports_url, reports_exit, drop_kills_process}` (fake command: `echo` / `sleep`) | planned |
| REQ-004 | Task 1 | `yuki-inbox tunnel::tests::public_url_*` (captured localhost.run / cloudflared / ngrok lines) | planned |
| REQ-005 | Task 2 | visual smoke (curl against the local URL; default tunnel once) | planned |
| REQ-006 | Task 2 | visual smoke + `pgrep -f localhost.run` empty after stop / close / ⌘Q | planned |
| REQ-007 | Task 2 | visual smoke (bogus command → error in the panel; `settings.yaml` holds `tunnelCommand`) | planned |
| REQ-008 | Task 3 | `cargo test -p yuki locales_test`, `.agents/skills/yuki-i18n/scripts/doc-parity.sh` | planned |

## Decision State

Blocking decisions:
- None.

Assumptions:
- Fixed `200` empty response. A provider that needs a challenge echo is a follow-up feature.
- Two explicit steps: `▸ listen` is local only; `▸ public url` is what talks to a third party.
- Limits 1 MB / 200 are constants, not settings.
- One inbox per window (each `Yuki` root), each on its own port.
- Received requests live in memory only and die with the listener's window.

Open questions (non-blocking, decided in execution):
- Shortcut: ⌘⇧I if free in `main.rs`, else palette + status line only.
- Body view: reuse the response body helpers if they don't need a `RequestEditor`; else `serde_json::to_string_pretty` in a read-only mono block.

Approval required before execution:
- User approval of this plan.

## Ownership

Allowed write paths:
- `crates/yuki-inbox/**`, `Cargo.toml`, `Cargo.lock`, `app/Cargo.toml`
- `app/src/{inbox,inbox_panel}.rs` (new), `app/src/{main,workspace,chrome,palette,prefs,settings,settings_view,windows}.rs`
- `app/locales/pt-BR.yml`, `AGENTS.md`, `README.md`, `README.pt-BR.md`, `docs/features.md`, this plan and its brief

Read-only paths:
- `crates/yuki-oauth/src/loopback.rs` (listener precedent), `app/src/toolbox_panel.rs` (panel precedent), `app/src/mcp_view.rs` (status chip precedent)

Forbidden paths:
- `crates/yuki-mcp/**`, `crates/yuki-http/**`, `vendor/**`

## Libraries

| Library | Version | Doc ref | Why |
|---|---|---|---|
| hyper | 1 (lockfile 1.10.1), features `server`, `http1` | https://docs.rs/hyper/1/hyper/server/conn/http1/ | Correct HTTP/1 parsing (content-length, chunked) instead of a hand-rolled reader |
| hyper-util | 0.1 (lockfile), `tokio` | https://docs.rs/hyper-util/0.1/hyper_util/rt/struct.TokioIo.html | tokio stream adapter |
| http-body-util | 0.1 (lockfile) | https://docs.rs/http-body-util/0.1/http_body_util/struct.Limited.html | read the body up to the cap |

## Tasks

Execution: single workstream, inline by the Coordinator, tasks in order.
Before the first edit: run `cargo test --workspace` once and record the baseline here.

### Task 1 - Engine crate `yuki-inbox`

Objective: listener + tunnel process, tested without UI.

Files:
- Create: `crates/yuki-inbox/{Cargo.toml,src/lib.rs,src/listen.rs,src/tunnel.rs}`
- Read: `crates/yuki-oauth/src/loopback.rs`

Steps:
- [ ] `listen() -> Result<(Listener, UnboundedReceiver<Received>), YukiError>`: accept loop on the current tokio runtime, one task per connection, `Listener { port }` aborts the loop on drop.
- [ ] Per request: read at most `MAX_BODY` (1 MB) of the body, set `truncated`, send `Received`, answer `200` with `Content-Length: 0`.
- [ ] `tunnel::start(command, port) -> (Tunnel, UnboundedReceiver<TunnelEvent>)` with `TunnelEvent::{Url(String), Failed(String)}`: `sh -c "exec <command>"` (so the pid is the tunnel, not a shell), `kill_on_drop(true)`, stdin null, stdout+stderr read line by line; exit before a URL → `Failed` with the last output lines.
- [ ] `tunnel::public_url(line) -> Option<String>`: an `https://` URL with no path, whose host is not the tunnel provider's own site. Capture real output lines from localhost.run and cloudflared first and write the tests from them.
- [ ] `DEFAULT_TUNNEL` constant: `ssh -o StrictHostKeyChecking=accept-new -o ServerAliveInterval=30 -R 80:localhost:{port} nokey@localhost.run`.
- [ ] Tests from the Traceability Matrix.

Verification:
- Command: `cargo test -p yuki-inbox && cargo clippy -p yuki-inbox --all-targets -- -D warnings`
- Expected result: green.

Stop conditions:
- localhost.run no longer accepts keyless `nokey@` sessions, or its output carries no parseable URL → stop and ask for another default.

### Task 2 - Panel, state, pref

Objective: the inbox in the app.

Files:
- Create: `app/src/inbox.rs` (state on `Yuki`: listener, tunnel, `VecDeque<Received>` capped at 200, selected, tunnel status; start/stop; the `cx.spawn` loops draining both receivers), `app/src/inbox_panel.rs` (render + `on_actions`)
- Modify: `app/src/main.rs` (mod, `ToggleInbox` action, binding), `workspace.rs` (field, right-panel slot with its own group id digit, mutual exclusion with vars/git/toolbox), `chrome.rs` (status chip while listening; `:inbox` entry), `palette.rs` (command), `prefs.rs` (`tunnel_command`), `settings.rs` + `settings_view.rs` (the field in general, placeholder = default), `windows.rs` only if closing a window doesn't already drop its `Yuki`
- Read: `app/src/toolbox_panel.rs`, `app/src/mcp_view.rs`

Steps:
- [ ] `Backend.rt.spawn` runs `listen` / `tunnel::start` (tokio); the UI drains the receivers from `cx.spawn` and `cx.notify()`s. The tokio tasks capture nothing of `Backend`.
- [ ] Panel per the brief: header (`▸ listen` / `■ stop`, URLs, `▸ public url`, tunnel error), list, detail.
- [ ] Panel visibility is a separate flag from the listening state; the chip opens the panel.
- [ ] Stop on `■ stop`; dropping `Yuki` drops listener and tunnel (check close-window and `windows::quit`).
- [ ] Pref field + autosave path the general section already uses for prefs.

Verification:
- Command: `cargo build -p yuki && cargo clippy -p yuki --all-targets -- -D warnings`, then skill `yuki-visual-smoke` on `YUKI_DATA_DIR=/tmp/yk`: every Acceptance Criterion of the brief, including `pgrep -f localhost.run` after stop / close / ⌘Q.
- Expected result: all criteria observed; no leftover process.

Stop conditions:
- The panel can't stay under the 250-line target without a third file → split, don't ask.
- Keeping the tunnel alive needs a change in `crates/yuki-mcp` or `vendor/` → stop.

### Task 3 - Copy and docs

Files:
- Modify: `app/locales/pt-BR.yml`, `README.md`, `README.pt-BR.md`, `AGENTS.md` (layout: `crates/yuki-inbox`, `inbox.rs`, `inbox_panel.rs`; trim elsewhere to stay under 200 lines)

Steps:
- [ ] Every new `t!` key in `pt-BR.yml` (skill `yuki-i18n`).
- [ ] README section "Webhook inbox" in both languages: what it does, that the public URL goes through the tunnel provider, how to change the command, the 1 MB / 200 limits.
- [ ] AGENTS.md lines.

Verification:
- Command: `cargo test -p yuki locales_test && .agents/skills/yuki-i18n/scripts/doc-parity.sh && wc -l AGENTS.md`
- Expected result: green, in sync, < 200.

## Validation

status: clean

| # | Check | Result | Note |
|---|---|---|---|
| V-001 | Every REQ maps to at least one Task | pass | |
| V-002 | Every Task has Verification (command + expected) | pass | |
| V-003 | No blocking decision left open (Decision Gate) | pass | third-party default accepted by the user |
| V-004 | Parallel workstreams have non-overlapping write paths | n-a | single workstream |
| V-005 | Every Worker row in Launch Spec maps to one Task | n-a | no launch spec |
| V-006 | Traceability Matrix has no `gap` row | pass | |
| V-007 | Every new/version-pinned library has a `Libraries` row with a doc ref | pass | all already in the lockfile |

## Final Verification

- Command: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
- Expected result: green; failures compared against the pre-edit baseline.
- Smoke on `/tmp/yk`: the brief's Acceptance Criteria.

## Risks

- RISK-001: `public_url` picks a banner link instead of the tunnel URL. Mitigation: tests written from captured real output; the URL shown is what the user copies, so a wrong pick is visible at once.
- RISK-002: Orphan tunnel process after a crash (`kill_on_drop` doesn't run on SIGKILL). Accepted: an idle `ssh` to a dead local port; the provider drops it when the session ends.
- RISK-003: Anyone who learns the public URL can post to the machine while the tunnel is up. Bounded by loopback bind, fixed empty response, 1 MB / 200 caps, and the status chip that shows the listener is on.
- RISK-004: localhost.run changes its free keyless access. The command is a pref; the default is one constant.
- RISK-005: Payloads cross the tunnel provider in clear after TLS termination. Stated in the README section.

## Review Findings

Pre-execute self-review, 2026-12-04.

| # | Severity | Area | Finding | Decision | Status |
|---|---|---|---|---|---|
| 1 | P1 | tunnel | `sh -c <cmd>` + `kill_on_drop` kills the shell and can leave `ssh` running. | `exec` in the shell line; `drop_kills_process` test; `pgrep` in the smoke. | applied |
| 2 | P1 | security | A tunnel command stored with the workspace would let a cloned repository run code. | CON-003: `settings.yaml` only. | applied |
| 3 | P2 | UI | Listener state on the panel struct (toolbox precedent) would stop receiving when the user switches to vars/git. | REQ-006: state on `Yuki`, visibility separate, status chip. | applied |
| 4 | P2 | tunnel | "First `https://` in the output" is wrong for cloudflared (terms link comes first). | REQ-004 rule + tests from captured output. | applied |
| 5 | P2 | scope | Starting the tunnel together with the listener would contact a third party on every `▸ listen`. | Two steps; `▸ public url` explicit. | applied |

## Post-execute Updates

| # | Severity | Area | Finding | Decision | Status |
|---|---|---|---|---|---|
| 1 | P2 | scope | The user asked, after seeing the panel, for a richer detail (meta line, body/headers tabs, highlighted body) and four actions: configurable reply, cURL, save as request, replay. | Reply in `yuki_inbox::reply` (`fill`, tests); replay in `yuki_inbox::replay` (raw forward, test); save goes through `paste_curl::apply` (round-trip test in `inbox_actions`). | applied |
| 2 | P2 | UI | Status line crowded (10 `:hints`). | Panels/screens became icons (`status_panels.rs`); 4 placements rendered, the user picked split (sidebar icon left, rest right); the two response-layout icons merged into one toggle. | applied |
| 3 | P2 | UI | Picking a request kept settings/environments open over it. | `open_request` closes those screens; session/git restores use `open_tab`. | applied |
| 4 | P2 | UI | Reply-body tooltip was cut by the window edge. | Hint text under the field instead. | applied |
| 5 | P2 | scope | User asked for a tunnel choice and whether ngrok needs installing. | Settings → general → inbox tunnel: localhost.run / ngrok (+ fixed domain) / command (`inbox_tunnel.rs`, `Prefs::tunnel`); settings says whether ngrok is found (`yuki_inbox::installed`). | applied |
| 6 | P2 | UI | User asked for a chip naming the channel; headers weren't copyable. | Channel chip on the public row (the running tunnel, else the picked one); headers are `SelectableText` runs (drag + ⌘C). | applied |
| 7 | P1 | settings | (diff-review) A tunnel edit closed within 400 ms never reached disk. | `SettingsScreen::flush` writes a pending tunnel edit (`General::take_pending_save`). | applied |
| 8 | P2 | security | (diff-review) The network-supplied method went unquoted into the copied cURL. | `q(&r.method)`; cURL copies are `mark_seen` (no self-offered import). | applied |
| 9 | P2 | UI | (diff-review) A selected request dropped by the 200 cap blanked the detail. | Selection falls back to the newest. | applied |
| 10 | P2 | patterns | (diff-review) `inbox_panel.rs` 403 lines; `workspace.rs` grew unsplit; `status` outside `t!`; tunnel used `$SHELL -lc` unlike the shell-env feature. | `inbox_detail.rs`; tab opening → `tab_open.rs` (workspace.rs 703 → 601); `t!("status")`; tunnel and `installed` run `/bin/sh` with `resolve::system_env_snapshot`'s PATH, started off the UI thread. | applied |
| 11 | P2 | trim | (diff-review) Duplicate labels/keys, unused re-exports, two header lists, 1xx status. | `TunnelKind::name`; trimmed `pub use`; reused "copied as cURL"; one `kept_header`; status clamped to 200–599; exit message skips logfmt and bare `ERROR:` lines. | applied |

Baseline (pre-edit): `cargo test --workspace` all green.
Evidence (2026-12-04, after the diff-review fixes): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -D warnings` clean; `cargo test -p yuki -p yuki-inbox` green (yuki 60, yuki-inbox 16); `locales_test` and doc-parity in sync. Smoke on `/tmp/yk`: local listen + curl (200, JSON indented, headers selectable/⌘C); localhost.run gave `https://….lhr.life` and an internet request landed; ngrok (random domain) gave `https://….ngrok-free.app` and a request landed; ngrok with an unowned domain showed its readable error; reply `202` + `{{body.challenge}}`/`{{query.hub.challenge}}` echoed; replay answered 200; cURL with method `X|echo` copied quoted, no import offer; save created `POST /orders/hook` with params/headers/JSON body; a ngrok domain typed and closed at once persisted; no `ssh`/`ngrok` left after ■ stop, window close and ⌘Q; settings and environments close on a sidebar request click.
Not exercised in the UI: the 200-request cap and the 1 MB cut (engine-tested), cloudflared, ngrok with an owned fixed domain, a Finder launch (the test app ran from a shell, whose PATH already had Homebrew's).
