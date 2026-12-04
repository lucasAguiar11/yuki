---
feature_id: FEAT-20261204-webhook-inbox
status: done
owner: TBD
depends_on: []
impacts: [engine-new-crate, right-panel, status-line, settings-general]
adr: []
plan: docs/plans/FEAT-20261204-webhook-inbox-plan.md
---

# FEAT-20261204-webhook-inbox - Webhook inbox (receive requests on a public URL)

## Objective

Testing a webhook needs somewhere for the provider to call. Yuki listens on a
local port, optionally runs a tunnel command that gives that port a public
`https://` URL, and lists every request that arrives with its headers and body.

## Scope

- Panel `inbox` on the right (like vars / git / toolbox), opened by a shortcut,
  the command palette and the status line.
- `▸ listen` binds `127.0.0.1:<os-assigned port>` and shows
  `http://localhost:PORT` (click copies). Every request is answered `200` with
  an empty body.
- `▸ public url` (only while listening) runs the tunnel command with `{port}`
  replaced and shows the first public URL the command prints (click copies).
  The command's failure or exit shows in the panel; the local listener stays.
- Tunnel command: one field in settings → general, machine-local
  (`settings.yaml`, never in a workspace). Empty = the default,
  `ssh … -R 80:localhost:{port} nokey@localhost.run` (macOS ships `ssh`; no
  install, no account). Any other tunnel works by changing the line
  (`cloudflared tunnel --url http://localhost:{port}`, `ngrok http {port}`, …).
- List, newest first: `POST /path · 14:02:11`. Selecting one shows its headers
  and body (JSON indented), mono; the body copies on click.
- Limits: a body over 1 MB is cut and marked `truncated`; only the last 200
  requests are kept.
- Listening outlives the panel: closing the panel keeps it on, and the status
  line shows a chip with the count while it is. `■ stop` ends the listener and
  the tunnel; so does closing the window or quitting.

## Non-Goals

- Signature checks; requests kept on disk.
- Added during execution at the user's request: configurable reply (status +
  body with `{{body.x}}` / `{{query.x}}` echoes), copy as cURL, save as
  request, replay to another base, selectable headers; tunnel choice in
  settings (localhost.run / ngrok with fixed domain / command, ngrok install
  check) and a channel chip; status-line panel icons; picking a request closes
  settings/environments/import screens.
- A relay service (smee, Hookdeck) or a tunnel client built into the binary.
- MCP tools for the inbox.

## Acceptance Criteria

- [ ] `▸ listen` then `curl -d '{"a":1}' http://localhost:PORT/hook?x=1` → the
      caller gets `200`; the list shows `POST /hook?x=1` with the time; opening
      it shows the headers and the indented JSON.
- [ ] `▸ public url` with the default command shows an `https://` URL, and a
      request to it lands in the list.
- [ ] A tunnel command that doesn't exist shows its error; the local URL keeps
      working.
- [ ] Closing the panel keeps receiving (the chip counts); `■ stop`, closing the
      window and ⌘Q leave no tunnel process behind.
- [ ] A 2 MB body is stored as its first 1 MB, marked truncated; the 201st
      request drops the oldest.

## Blocking Decisions

None. Accepted by the user: the default tunnel is a third party
(localhost.run), started only by an explicit `▸ public url`.

## Impact

- Allowed write paths: `crates/yuki-inbox/**` (new), `Cargo.toml`, `Cargo.lock`,
  `app/Cargo.toml`, `app/src/{inbox,inbox_panel}.rs` (new),
  `app/src/{main,workspace,chrome,palette,prefs,settings_view,settings,windows}.rs`,
  `app/locales/pt-BR.yml`, `AGENTS.md`, `README.md`, `README.pt-BR.md`, docs.
