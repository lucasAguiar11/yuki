---
feature_id: FEAT-20261208-mcp-app-tools
status: done
owner: TBD
depends_on: [FEAT-20261204-webhook-inbox]
impacts: [mcp, port-forwards, webhook-inbox, git, import, load]
adr: []
plan: docs/plans/FEAT-20261208-mcp-app-tools-plan.md
---

# FEAT-20261208-mcp-app-tools - MCP tools for port forwards, webhook inbox, load, import and git

## Objective

Agents can use what the app added since the MCP server shipped: the port
forwards, the webhook inbox, load runs, collection import and the workspace
git.

## Scope

- `forward.list`, `forward.start`, `forward.stop`: only the forwards the user
  saved. The agent never creates one, since a forward spawns `kubectl`/`ssh`
  and the agent would control its arguments. A prod forward (`PortForward::prod`)
  is refused.
- `inbox.start` (optionally the public tunnel the user configured),
  `inbox.list`, `inbox.get`, `inbox.set_reply`, `inbox.stop`, all on the active
  window's inbox. Replay stays out (the agent has `request.send`).
- `request.load`: a load run through `ApiBackend::load_http`, with agent
  checks (an environment is required when personal ones exist; link-local and
  cloud-metadata targets are refused).
- `workspace.import`: a collection file into a new or existing workspace (the
  app's import, secrets sealed).
- `git.status`, `git.commit` (stages everything), `git.pull` (conflicts are
  listed, left for the app's git panel).

## Non-Goals

Creating or editing forwards, inbox replay, git push/branches/conflict
resolution, export.

## Acceptance Criteria

- [x] `tools/list` shows the new tools; calling one with the app open does the
      same thing the UI does, and the windows show the result (tree reloads,
      git panel, inbox panel, forward state).
- [x] A prod forward or an unknown port is refused with a clear message.
- [x] `inbox.start` → curl to the URL it returned → `inbox.get` returns that
      request.
- [x] `request.load` returns status counts, p50/p95/p99, req/s and the
      history id of the sample.

## Blocking Decisions

Resolved with the user (2026-12-08): the agent may open the public tunnel;
"etc" = load + import + git (status/commit/pull).

## Impact

Allowed write paths: `crates/yuki-mcp/src/{api/mod.rs,api/app_tools.rs,api/request/load.rs,api/tools/request.rs,server.rs}`,
`app/src/{mcp,mcp_tools,mcp_forwards,mcp_inbox,mcp_repo,main,backend,windows}.rs`, `app/src/forwards.rs`,
`README.md`, `README.pt-BR.md`, `AGENTS.md` (layout line, proposed), docs.
