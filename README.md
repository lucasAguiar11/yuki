<img src="app/assets/logo.svg" width="96" alt="Yuki">

# Yuki

**English** · [Português](README.pt-BR.md)

A native, keyboard-first API console for macOS, written in Rust on GPUI: an open-source Postman alternative. One document per request (`GET ▸ url`), monospace wherever there's data, color only where it means something. Website: [lucasaguiar11.github.io/yuki](https://lucasaguiar11.github.io/yuki/).

Download `Yuki-macos-aarch64.dmg` (Apple Silicon) or `Yuki-macos-x86_64.dmg` (Intel) from the [latest release](https://github.com/lucasAguiar11/yuki/releases/latest) and drag Yuki to Applications (it updates itself afterwards: a `✓ vX · what's new` chip in the status line shows what changed, and settings → about → changelog has every release's notes), or run it from source.

**First launch.** Yuki isn't signed with an Apple Developer certificate or notarized yet, so macOS refuses to open it the first time ("Apple could not verify…"). Allow it once by hand: try to open it, then System Settings → Privacy & Security → **Open Anyway**. Or from a terminal:

```bash
xattr -dr com.apple.quarantine /Applications/Yuki.app
```

Updates installed by Yuki itself don't need this step.

## Run

```bash
cargo run -p yuki                        # dev
YUKI_DATA_DIR=/tmp/yk cargo run -p yuki  # isolated data dir
YUKI_LANG=pt-BR cargo run -p yuki        # force a UI language (default: system)
cargo build --release -p yuki
```

## Keys

| Key | Action |
|---|---|
| ⌘↵ | send request |
| ⌘P / ⌘⇧P / ⌘O | go to request / commands / switch workspace |
| ⌘⇧O | open a workspace in a new window (or ⌘-click / right-click one on the welcome screen); a workspace open in another window is brought forward |
| ⌘N / ⌘⇧N | new request / new folder |
| ⌘E | toggle the request editor |
| ⌘⌥L | response beside / below the request |
| ⌘⇧E | variables panel |
| ⌘⌥E | environments and variables |
| ⌘⇧G | git panel |
| ⌘⇧T | toolbox: base64, JWT, URL, hashes, timestamps, QR code, password, UUID |
| ⌘⇧I | webhook inbox |
| ⌘⇧F | port forwards |
| ⌘, | settings: general (every workspace), workspace, appearance, theme |
| ⌘B | toggle sidebar |
| ⌘W / ⌃⇥ / ⌃⇧⇥ | close / next / previous tab |
| ⌘S | save now (edits already autosave) |

## Data

Everything lives in `~/Library/Application Support/dev.yuki` (override with `YUKI_DATA_DIR`) as plain YAML: one folder per workspace, each its own git repository. A workspace can also live in a folder of yours (a repo, a project folder): ⌘O → **+ open folder…** creates a new workspace in an empty folder or opens the one already there (a clone, say); Yuki only keeps a link to it. Settings → workspace shows where it lives and **move…** takes it, `.git` included, to another empty folder. Settings → general → **workspaces folder** puts them all in one folder of yours (a subfolder each, named after the workspace); new imports land there too. Voleeo workspaces can be imported (copied, never linked) from the command palette.

## Settings

**General** applies to every workspace on this machine (never committed); **workspace** applies to one. When both set something, they combine like this:

| Setting | General + workspace |
|---|---|
| user-agent | the workspace's (its `User-Agent` header) wins; empty falls back to general's; empty there sends `Yuki`. A request or folder header beats both. |
| certificates | each workspace picks **as general**, **accept invalid** or **verify**; only **as general** follows the general box |
| dns | the lines add up; for the same host, the workspace's line wins |
| shell env | the names add up |

General also sets how workspaces open: **in this window** or **in a new window** (⌘O and the welcome list; ⌘⇧O and ⌘-click do the other one). Agents sending over MCP get the same rules.

**Proxy.** Settings → general → **proxy** sends every request through an HTTP, HTTPS or SOCKS5 proxy (`http://proxy.corp:3128`, `socks5://127.0.0.1:1080`; `user:pass@` before the host if it asks for a login). `localhost`, `127.x` and hosts with a **dns** line go direct. Empty connects directly. The request's **log** tab shows which proxy a send went through. Machine-local, never committed; NTLM, WebSocket, gRPC, OAuth "get token" and the updater don't use it yet.

**Client certificates (mTLS).** Settings → workspace → **client certificates**: **+ add certificate** picks a PEM certificate; **choose** in the row's **key** column picks its key (leave it as is if the file holds both), and the row's **host** says which server it's for (`dce.fazenda.pr.gov.br`). A send uses the row for its host, else the one left without a host; it presents it when the server asks for one, and the request's **log** tab names it. Keys in PKCS#8 (`BEGIN PRIVATE KEY`) also work with servers that ask mid-connection (IIS, government APIs). Machine-local, never committed. NTLM, WebSocket and gRPC don't use them yet.

**Themes.** Settings → **theme** picks the **mode** — **dark** (default), **light** or **system** (follows macOS, switching as it does) — and a theme for each: **Yuki Console** and **Yuki OLED** (dark; OLED is true black), **Yuki Violet** (matte dark, violet accents) and **Yuki Paper** (light) come with the app, plus classic palettes: Dracula, Nord, One Dark, Tokyo Night, Gruvbox (dark and light), Catppuccin (Mocha and Latte), GitHub (dark and light), Cursor Dark, CodeSandbox, Vesper and Solarized Light. **Glass**, a slider from off to 70%, lets the blurred desktop show through the window under any theme; a theme file whose `background` has alpha below `ff` does it too. Your own themes are JSON files in `themes/` inside the data dir (**show in Finder** opens it), in the same format as the bundled ones (`app/themes/yuki-console.json`); Yuki reads them when it gets focus, and a file that doesn't parse is listed there instead. Below the selects, every color of the theme in use: bundled ones are read-only, **duplicate to edit** copies one into your folder; click a color to type its hex or pick it — the app changes as you edit and the file is saved a moment later. Fonts stay as set in appearance.

## Variables and functions

`{{ NAME }}` in the URL, params, headers, body or auth resolves from the active environment (and folder variables) at send time. Functions start with `$` and generate a fresh value per occurrence: `{{ $fake.fullName() }}`, `firstName`, `lastName`, `email`, `phone`, `cpf`, `cnpj` (masked; `cpfDigits`, `cnpjDigits` for digits only), `uuid`, `lorem`, `number`, `password`, `date`, `username`, `company`, `street`, `city`, `zipCode`, `jobTitle`, `url` (all `$fake.*`), plus `{{ $uuid.v4() }}` and `{{ $timestamp.iso() }}` / `unix` / `unixMs` / `date` / `time`. Type `$` to pick one (the list shows a sample of each); the response's **log** tab shows the values that were sent.

**Values from a response.** Click a value in a JSON response (say `access_token` of a login) and press `→ variable` (⌥↵): name it and the active environment gets `TOKEN = {{ $response.body(requestId="…", selector="$.data.access_token") }}` (a name already in use gets a suffix, `TOKEN_2`; typing one asks for a second ↵ before replacing it). It's a pointer to the login's latest response: send the login again for a new token. A login never sent yet is sent first, once; after that it isn't repeated behind your back, since a source can have side effects (an order, an SMS). The bar under the response lists the variables that read it (✕ removes one).

No variable needed: in any template field — a folder's or the workspace's auth included — type `$response.` and the autocomplete lists the fields of each request's latest JSON response (`login › $.accessToken`); keep typing to narrow it, `$response.login.token` (request name, then field). Plain `$` offers `$response.…` at the top, and `$token` alone also finds matching fields. Picking one inserts the same `$response.body(…)` pointer.

**Preview tab.** Clicking a request opens it in a preview tab (name in italics) that the next click replaces, so browsing the tree doesn't pile up tabs. Double-click it (in the sidebar or the tab), edit it or send it and the tab stays.

**Focus on a folder.** Right-click a folder → **focus on this folder**: the sidebar shows only what's inside it, under a `folder / subfolder ✕` bar (✕ shows the whole tree again). New requests and folders land inside it, it's remembered per workspace, and ⌘P still finds every request; locating a request outside it leaves the focus.

**Folders and the workspace.** Clicking a folder expands/collapses it; its ⚙ (or right-click → **folder auth & headers…**) opens it as a tab: auth, variables, headers and notes for every request inside it and its subfolders. A request with auth `inherit` — the default for new ones — sends the nearest folder's auth, else the workspace's; headers stack workspace → folders → request, the nearer one winning on the same name. Right-click the empty sidebar → **workspace auth & headers…** edits the workspace level.

**Variations.** One request, several ways to send it — say `admin` and `user` tokens — instead of duplicates. The `base ▾` chip left of the request tabs lists them: **new variation…** copies what's on screen (URL, params, headers, body, auth) into a new variation and makes it active. Each variation is independent: editing one never changes the base or the others, and editing the base never changes them. Pick a variation to send it. The active variation is saved in the request file, so the team shares it. Over MCP, `request.send` takes `variation` (name or id). Exporting to Postman, Insomnia or Yaak turns each variation into its own request right after the base (`me · admin`); a Voleeo bundle keeps them as variations.

**Comments in JSON bodies.** `// …` and `/* … */` in a JSON body stay in the request but are removed when it's sent (a comma left before `}` or `]` too), so you can comment out a field.

**Request settings and load runs.** The `settings` tab of a request sets its **timeout** (ms, from connect to the last body byte; empty uses the 30,000 ms default) and **redirects** (follow or not — off, the 3xx is the response — and the max to follow, 10 by default); they're saved in the request file. **Load** sends the request N times, P at a time, and shows the count per status, the errors, min / avg / p50 / p95 / max time and requests per second. The request is resolved once, so every send carries the same values (`$fake` included). One answer goes to history (the first 2xx); its **log** tab lists every send as it finished (number, status or error, time) — ▸ opens that send's request and response (headers, bodies) — then the run's summary. It's kept with the answer, so history reopens it.

**Compacted XML.** Fiscal web services (SEFAZ: NF-e, DC-e…) reject an XML with line breaks or spaces between tags. Tick **xml → send compacted** in the request's `settings` tab: the editor keeps it indented and the send (history and **log** included) goes without that whitespace. Text inside tags, CDATA and comments are kept. Signed XML has to be signed already compacted.

**JSON as a table.** When a JSON response holds a list of objects (the root, `items`, `data`…), its **preview** tab shows it as a table: one row per object, one column per field. **filter rows** keeps the rows where any cell has the text; a click on a cell shows it in full under the table, selectable, with **copy** (JSON kept inside a string comes out indented). When the request or the response says it pages, **‹ page 1 / 7129 ›** sets the request's page param to the next or previous page and sends it. It presumes the fields: the param is the page-like one the request already sends (`page`, `pageNumber`…, else `page`); the count is `totalPages`, `pageCount` or `lastPage`, or total items over page size (`total`/`totalItems` ÷ `limit`/`per_page`), at the top or one object down (`pagination`, `meta`); with no page sent, the current one comes from the body. When that guesses wrong, set them under **pages** in a folder's tab (for its requests and subfolders) or in a request's **settings** tab (wins over the folder's). In the **body** tab, **expand strings** shows JSON kept inside text fields as objects — view only: copy and **→ variable** still use the body as received.

**Counters.** A scenario that must not collide with the last one (`"externalCode": "yuki-{{run}}"`) starts each round with a new number. In the first request, right-click the `run` chip (URL, headers or body) → **+1 before each send**: every send of that request bumps it by one before it resolves — `001` → `002`, zeros kept, `999` → `1000` — so it already goes with the new value and the requests after it read the same one. The chip gets a dot and the line under the URL shows `↑ run 010`, the value the next send goes with; right-click the chip again to turn it off. The value changes where it's defined: the nearest folder that has it, else the active environment, else global. Values that aren't plain numbers are left alone. Sends over MCP count too; copying as cURL doesn't.

## Import / export

⌘⇧P → **Import collection…** (or ⌘O → **+ import collection…**) reads a Voleeo bundle, Yaak, Postman (v2.0/2.1), Insomnia (v4 JSON or v5 YAML), OpenAPI/Swagger or Bruno file: pick what comes in from the tree, into a new workspace or into a folder of any existing one. Auth and headers set on the collection or a folder are copied onto each request. **Export workspace…** writes the open workspace as Voleeo, Yaak, Postman (environments as sibling files) or Insomnia v4; tick **folders** to export only those (with their subfolders; the folders above them come along for the auth, headers and variables they pass down), or right-click a folder → **export folder…**. Secret values are left empty unless you tick **include secrets**.

A `curl …` command pasted into the URL bar (DevTools **Copy as cURL**, API docs) becomes the open request: method, URL and query, headers, body and basic auth. Copy one anywhere and come back to Yuki: **▸ import cURL** shows in the status bar and makes it a new request in one click (✕ dismisses it).

## Webhook inbox

⌘⇧I (or the webhook icon in the status bar) → **▸ listen** opens a port on this machine (`http://127.0.0.1:PORT`, click copies it) and lists every request that arrives, newest first: method, path and time. Pick one to see its body (highlighted, JSON indented) or its headers (select and ⌘C); **cURL** copies it as a command, **save** makes it a request in the workspace, and **▸ replay** sends it again — same method, path, headers and body — to the **replay to** base (your local server, say). Every request gets the **reply**: `200` with an empty body unless you change it; `{{body.field}}` and `{{query.name}}` in the reply body take that value from the request, for providers that ask for a challenge back (`{{query.hub.challenge}}` for Meta, `{{body.challenge}}` for Slack). **▸ public url** runs a tunnel and shows its `https://` address for the provider to call; settings → general → **inbox tunnel** picks which:

| Tunnel | Needs | Address |
|---|---|---|
| **localhost.run** (default) | nothing: the `ssh` macOS ships, no account | changes every time and from time to time; the free tier is slowed down |
| **ngrok** | `brew install ngrok`, then `ngrok config add-authtoken <token>` once (settings says whether it's found) | fixed with your free domain from dashboard.ngrok.com → Domains; a new one each time if left empty |
| **command** | whatever it runs, `{port}` being the local port (`cloudflared tunnel --url http://127.0.0.1:{port}`) | the first `https://` address it prints with no path |

Payloads go through the tunnel provider's server. Bodies are kept up to 1 MB and the last 200 requests, in memory only. Closing the panel keeps listening (a green dot on the webhook icon); **■ stop**, closing the window or quitting stops the listener and the tunnel.

## Port forwards

⌘⇧F (or the cable icon in the status bar) lists the workspace's port forwards: a cluster service or a port behind `ssh` made reachable on `127.0.0.1`, for the services you run locally. **+ from cluster** picks a kube context, then lists its services' ports (`kubectl get svc -A`); each one you pick is added with its own port as the local one, or the next free port when that one is taken. **+ kubectl** and **+ ssh** add a blank one; click a row to edit it.

| Kind | Runs |
|---|---|
| **kubectl** | `kubectl --context C -n N port-forward --address 127.0.0.1 svc/x LOCAL:REMOTE` |
| **ssh** | `ssh -N -L 127.0.0.1:LOCAL:REMOTE_HOST:REMOTE HOST` (key or agent: no password prompt) |

**▸** starts one, **▸ all** every complete one. It's up (green) once the local port answers. If it never comes up, the row shows why (an expired login, no VPN, a wrong name); once it has been up, it reconnects by itself when it drops (a pod restart), retrying after 1 s up to every 30 s. A port something else already listens on is reported with its owner instead. Contexts with `prod` in the name are marked ⚠. The list is machine-local (`portForwards` in `workspace-settings.yaml`, never in git); forwards keep running across workspaces and windows, and stop when Yuki quits. They can also be started and stopped from the [menu bar](#menu-bar).

## Menu bar

Yuki's cat sits in the macOS menu bar while the app runs, and closing the last window keeps it running there (quit with ⌘Q or **quit Yuki**). Its menu lists:

- **requests** pinned with right-click → **pin to menu bar**: a click sends one (through the same pipeline as the app, in its workspace's environment) and shows the status and time beside it. Pins are this machine only (`settings.yaml`).
- **port forwards** of every workspace: a click starts a stopped one or stops a running one (✓). The cat turns red while one fails and orange while one is reconnecting.
- **inbox** of each open window: start or stop listening, copy the URL, the last request received. A request that arrives while its window isn't in front also shows as a macOS notification (from `Yuki.app` only).
- **open window** and **quit Yuki**.

## MCP

While Yuki is open, AI agents can list, create, edit and send your requests (HTTP, WebSocket, gRPC), environments, cookies, history and snapshots over MCP. The client launches `yuki mcp`, a stdio bridge to the running app — no token or port to configure.

They can also use what lives in the app: start and stop the **port forwards** you saved (`forward.*`; never create one, never a `prod` context), run the **webhook inbox** and read what it received (`inbox.*`, including the public tunnel you configured), run a **load test** (`request.load`), **import** a collection file (`workspace.import`) and **commit/pull** a workspace (`git.*`; pull conflicts stay for you in the git panel).

**1. Find the binary.** Installed app: `/Applications/Yuki.app/Contents/MacOS/yuki`. From source: `target/release/yuki` (after `cargo build --release -p yuki`). Use the absolute path.

**2. Add it to your client** — easiest from the app: click `● mcp` in the status line (or settings → agents (mcp)), pick the client and copy the snippet, already filled with this binary's path. By hand (built from source? swap in your path):

| Client | Setup |
|---|---|
| Claude Code | `claude mcp add -s user yuki -- /Applications/Yuki.app/Contents/MacOS/yuki mcp` |
| Codex | `codex mcp add yuki -- /Applications/Yuki.app/Contents/MacOS/yuki mcp` |
| Cursor | `~/.cursor/mcp.json` (or `.cursor/mcp.json` in a project), JSON below |
| Claude Desktop | `~/Library/Application Support/Claude/claude_desktop_config.json`, JSON below; restart it |

```json
{ "mcpServers": { "yuki": { "command": "/Applications/Yuki.app/Contents/MacOS/yuki", "args": ["mcp"] } } }
```

**3. Keep Yuki open.** `● mcp` in the status line is green while the server is up (with the number of connected agents) and red if it couldn't start. Ask the agent to "list my Yuki workspaces" to check.

- `open Yuki once` — the app never ran with this data dir: open it, then retry.
- `is Yuki running? no socket` — the app is closed: open it; the client reconnects on its next start.
- Running Yuki with `YUKI_DATA_DIR`? Give the bridge the same value: `"env": { "YUKI_DATA_DIR": "/tmp/yk" }` in the JSON, `-e YUKI_DATA_DIR=…` (Claude Code) or `--env YUKI_DATA_DIR=…` (Codex).

Agent edits show up in the sidebar at once; a request already open in a tab keeps what it had until you reopen it.

## Contributing

Issues and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). Security problems go through [SECURITY.md](SECURITY.md), never a public issue.

## License

MIT — see [LICENSE](LICENSE) and [NOTICE](NOTICE). The engine crates (`crates/yuki-*`) derive from Voleeo. The code is fully open; commercial use of the official binaries is covered by [docs/legal/TERMS.md](docs/legal/TERMS.md).
