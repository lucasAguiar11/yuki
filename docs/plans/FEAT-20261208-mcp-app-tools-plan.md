---
feature_id: FEAT-20261208-mcp-app-tools
status: done
owner: TBD
source: docs/features/FEAT-20261208-mcp-app-tools.md
adr: []
---

# FEAT-20261208-mcp-app-tools Implementation Plan

## Goal

The MCP server answers tools whose state lives in the app (forwards, inbox) or
needs app logic (import's secret sealing, git panel refresh), plus `request.load`.

## Delivery Routing

Preset: standard (brief + plan)
Routing evidence:
- New public MCP tools follow the existing naming (`domain.verb`); no data
  format change → no ADR.
- One vertical slice: one hook in the engine, handlers in the app → single
  workstream, inline.
Cost profile: balanced

## Requirements and Constraints

- REQ-001: `ApiBackend.app_tools: OnceLock<AppTools { defs, tx }>`; `tools()`
  lists them, `call_tool` forwards an unknown-to-the-engine name that `defs`
  has to the app over the channel and awaits the reply. With no app answering
  → error "the Yuki app isn't answering".
- REQ-002: `request.load` (engine): `load_http(..., agent: true)`; `total`
  default 100, `parallel` 10 (the engine clamps); report JSON.
- REQ-003: forward tools per the brief; `forward.start` waits until the run
  is up, failed or busy (≤ 30 s).
- REQ-004: inbox tools on the active window's `Yuki` (else the first window);
  `inbox.start { public }` waits for the tunnel URL or its failure (≤ 30 s).
- REQ-005: `workspace.import` via `Backend::import`; the windows reload.
- REQ-006: git tools via `yuki_git` on `Backend::ws_dir`; after commit/pull the
  window refreshes its tree and git panel.
- CON-001: `crates/` stays gpui-free (the hook is a tokio channel).
- CON-002: no prod forwards, no forward creation, no replay.

## Traceability Matrix

| REQ | Task | Test | Status |
|---|---|---|---|
| REQ-001 | Task 1 | `yuki-mcp` test: app tool listed and answered over the channel; missing app → error | covered |
| REQ-002 | Task 1 | existing `load_http` test updated (agent flag); MCP smoke | covered |
| REQ-003–006 | Task 2 | MCP smoke over `mcp.sock` against `/tmp/yk` | covered |

## Decision State

Blocking decisions: none (resolved 2026-12-08). Assumptions: the inbox of the
active window; git commit stages everything (same as the panel).

## Tasks

Execution: single workstream, inline.

### Task 1 - Engine hook + request.load

Files: `crates/yuki-mcp/src/api/{mod.rs,app_tools.rs,request/load.rs,tools/request.rs}`, `crates/yuki-mcp/src/server.rs`.
Verification: `cargo test -p yuki-mcp`.

### Task 2 - App tools

Files: `app/src/{mcp_tools,mcp_forwards,mcp_inbox,mcp_repo,mcp,main,backend}.rs`.
Verification: `cargo clippy -p yuki`; MCP smoke (each tool once, refusals included).

### Task 3 - Docs

README (both) MCP section lists the new tools.

## Validation

status: clean

| # | Check | Result | Note |
|---|---|---|---|
| V-001 | Every REQ maps to a Task | pass | |
| V-002 | Every Task has Verification | pass | |
| V-003 | No blocking decision open | pass | |
| V-004 | Parallel write paths disjoint | n-a | single workstream |
| V-006 | Traceability has no gap | pass | |

## Final Verification

`cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test -p yuki -p yuki-mcp`; MCP smoke.

## Risks

- RISK-001: An agent opens a public tunnel to the inbox (accepted by the user; the inbox only echoes its configured reply).
- RISK-002: Long load runs can outlast an MCP client's timeout; defaults are small.

## Post-execute Updates

| # | Severity | Area | Finding | Decision | Status |
|---|---|---|---|---|---|
| 1 | P1 | git | A second `git.commit` right after the first got "panel busy": the reply went out inside the op, before `git_op` cleared `git.busy`. | Wait for the panel to be idle before the op and before replying. | applied |
| 2 | P2 | forwards | `forward.start` on an incomplete saved forward reported "port taken". | Refused with its own message. | applied |

Evidence (2026-12-08): `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings` clean; `cargo test -p yuki -p yuki-mcp` 68 + 99 passed (new `app_tools_are_listed_and_relayed`); doc-parity in sync. MCP smoke through `yuki mcp` against `/tmp/yk`: tools/list has all 13; `forward.list`; `forward.start` prod → refused, unknown port → refused, bad context → `failed: … context was not found` in 0.5 s; `inbox.start` → POST → `inbox.list/get` (headers, body) → `set_reply 201 {{body.event}}` answered `{"got":"refund"}`; `request.load` without env → env required, with env → 30 × 200, p50/p95/p99; `git.commit` ×2 (second "nothing to commit"), `git.pull` fast-forward (the open window showed the new name), conflict → listed, `git.commit` during merge refused, no `<<<<<<<` on disk; `workspace.import` new workspace + env into existing; non-repo workspace refused.
Not exercised: `forward.start` reaching `up` (no reachable cluster), `inbox.start { public: true }` (would open a real tunnel).
