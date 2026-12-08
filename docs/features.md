# Features

<!-- Insert each row ordered by ID (date), not appended at a fixed bottom — keeps the index merge-safe across parallel worktrees. -->

| ID | Title | Status | Owner | Depends on | Impacted areas | Docs |
|---|---|---|---|---|---|---|
| FEAT-20261009-request-notes | Markdown notes per request (editor + preview) | done | TBD | - | `crates/yuki-storage/src/request/**`, `crates/yuki-git/src/lib.rs`, `app/src/{editor,document,notes,backend,git}.rs` | [brief](features/FEAT-20261009-request-notes.md), [plan](plans/FEAT-20261009-request-notes-plan.md), [adr](adr/ADR-20261009-request-notes-sidecar.md) |
| FEAT-20261013-import-export | Import/export Voleeo, Yaak, Postman, Insomnia | done | TBD | - | `crates/yuki-import/**`, `crates/yuki-export/**`, `app/src/{transfer,transfer_ui,import_view,import_render,export_view,workspace,palette,chrome,main}.rs` | [brief](features/FEAT-20261013-import-export.md), [plan](plans/FEAT-20261013-import-export-plan.md), [adr](adr/ADR-20261013-import-export-boundary.md) |
| FEAT-20261014-template-functions | Template functions for fake values (`$fake.*`, `$uuid.v4`, `$timestamp.*`) | done | TBD | - | `crates/yuki-mcp/src/resolve/**`, `app/src/{vars,complete}.rs` | [brief](features/FEAT-20261014-template-functions.md), [plan](plans/FEAT-20261014-template-functions-plan.md) |
| FEAT-20261014-response-vars | Response fields as variables (`$response.body`) | done | TBD | FEAT-20261014-template-functions | `crates/yuki-mcp/src/resolve/**`, `crates/yuki-mcp/src/api/request/send.rs`, `app/src/{capture,capture_view,response,backend,vars}.rs` | [brief](features/FEAT-20261014-response-vars.md), [plan](plans/FEAT-20261014-response-vars-plan.md) |
| FEAT-20261015-request-variations | Request variations (whole-field overrides, active one in the request YAML) | done | TBD | - | `crates/yuki-core/src/types/http.rs`, `crates/yuki-storage/src/request/**`, `crates/yuki-mcp/src/api/request/**`, `crates/yuki-{import,export}/**`, `app/src/{editor,document,draft,backend,secrets,variation}.rs` | [brief](features/FEAT-20261015-request-variations.md), [plan](plans/FEAT-20261015-request-variations-plan.md), [adr](adr/ADR-20261015-request-variations-inline.md) |
| FEAT-20261016-paste-curl | Paste a cURL command into the URL bar | done | TBD | - | `app/src/{paste_curl,editor}.rs` | [brief](features/FEAT-20261016-paste-curl.md), [plan](plans/FEAT-20261016-paste-curl-plan.md) |
| FEAT-20261204-webhook-inbox | Webhook inbox: local listener + tunnel choice, received requests in a panel | done | TBD | - | `crates/yuki-inbox/**` (new), `app/src/{inbox,inbox_panel,inbox_detail,inbox_actions,inbox_tunnel,status_panels,tab_open,main,workspace,chrome,palette,prefs,settings,settings_general,settings_view,windows,session,curl}.rs` | [brief](features/FEAT-20261204-webhook-inbox.md), [plan](plans/FEAT-20261204-webhook-inbox-plan.md) |
| FEAT-20261208-mcp-app-tools | MCP tools for port forwards, webhook inbox, load runs, import and git | done | TBD | FEAT-20261204-webhook-inbox | `crates/yuki-mcp/src/{api/app_tools,api/mod,api/request/load,api/tools/request,server}.rs`, `app/src/{mcp_tools,mcp_forwards,mcp_inbox,mcp_repo,main,backend,windows,inbox,transfer_ui}.rs`, READMEs | [brief](features/FEAT-20261208-mcp-app-tools.md), [plan](plans/FEAT-20261208-mcp-app-tools-plan.md) |
| FEAT-20261208-themes | Themes: pick, follow macOS light/dark, theme files, in-app color editor | in_progress | TBD | - | `app/themes/**`, `app/assets/{logo,sleep}.svg`, `app/src/{themes,theme_settings,theme_editor,theme_editor_view,prefs,main,workspace,settings,settings_view,chrome,response}.rs`, READMEs | [brief](features/FEAT-20261208-themes.md), [plan](plans/FEAT-20261208-themes-plan.md) |

## Status Values

- `draft`
- `blocked`
- `planned`
- `approved`
- `in_progress`
- `done`
- `deprecated`
