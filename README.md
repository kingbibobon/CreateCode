# CreateCode for Rust + Iced

A second front end for CreateCode, written in Rust with
[Iced](https://iced.rs) 0.14. It keeps the original local-first architecture:
the UI never talks to a provider or the filesystem directly. Every privileged
operation still goes through the existing Node daemon on
`127.0.0.1:4174` (providers, workspace files, shell, git, search, MCP,
extensions, deploy, terminal).

## Run

The Node daemon must be running first. It lives in `server/` and has no runtime
dependencies, so no `npm install` is needed:

```bash
# terminal one, from this repository
npm start             # or: node server/daemon.mjs

# terminal two, from this repository
cargo run
```

`npm start` and `npm run daemon` both run `node server/daemon.mjs`. To use a
daemon that is already running elsewhere, point `CREATECODE_DAEMON` (or
`CREATECODE_DAEMON_URL`) at it.

`cargo run --release` builds the optimised binary. The app reads the same
`~/.createcode` data directory, so chats, settings, keys, extensions and
workspace history are shared with the web/desktop app.

Environment variables:

- `CREATECODE_DATA` — data directory (default `~/.createcode`)
- `CREATECODE_WORKSPACE` — open this folder at start
- `CREATECODE_DAEMON` / `CREATECODE_DAEMON_URL` — daemon base URL (default `http://127.0.0.1:4174`)
- `CREATECODE_SHELL` — shell used by the daemon (unchanged)

## Test

```bash
cargo test
```

The suite covers the dependency-free model layer: Markdown, ANSI, diffs,
todos, questions, providers, conversation folding, usage aggregation and the
serde wire format. Tests do not need a window, a display server or the daemon.

## Layout

| Path | Responsibility |
| --- | --- |
| `server/` | Local Node daemon restored from the original app: auth, providers, workspace, tools, MCP, extensions, deploys |
| `shared/` | Daemon helpers for extensions, patches and ESM versioning |
| `src/model/` | Domain types, providers, prompt, Markdown, ANSI, diff, todos, ask, usage, tool metadata |
| `src/daemon/` | Authenticated HTTP client: session/CSRF, snapshots, SSE LLM, NDJSON terminal/deploy |
| `src/agent/` | Agent loop and provider adapters (`openai-chat`, `openai-responses`, `anthropic`, `gemini`) |
| `src/store.rs` | App state, `Message` actions, event queue, commands, compaction, titles |
| `src/ui/` | Iced views: window, sidebar, headerbar, chat, composer, settings and every panel |

The window is built once with `iced::application(App::new, App::update,
ui::view)`. Blocking daemon calls and agent turns run on worker threads and
push events into `EventQueue`; a 40 ms subscription drains them on the UI
thread. Approvals and `ask_question` block the worker on channels until the
card is answered or the run is stopped.

## Feature parity

- Chat with streaming, multi-round tool calls, stop, retry/backoff, usage and
  cost, AI titles, manual and automatic compaction, Build/Plan modes.
- Composer with attachments, model/effort/permission pickers, context meter,
  starter prompts and slash commands (`/new`, `/clear`, `/compact`, `/settings`,
  `/terminal`, `/help`).
- Sidebar with search, recent workspaces, per-workspace conversations and
  relative times; headerbar with Chat/Trajectory, context meter and actions.
- Markdown replies (headings, lists, quotes, tables, code with copy), tool cards
  with diffs, approvals and status, folded "Used N tools" clusters, todo card.
- Settings: providers and encrypted keys, live models and effort, chat display,
  tool permissions, appearance (light/dark/system, Liquid Glass choice), usage
  dashboard, workspace/Git state and about.
- Workspace panel with file tree, preview editor, Git operations; docked
  ANSI terminal; MCP panel with OAuth; extensions with sandbox/trust and risk;
  deploy panel with detection, logs and live URL; command palette; question
  overlay; toasts and confirmations.

The visual language follows the React app: Adwaita tokens, flat surfaces,
18 px cards, 256 px sidebar, 48 px headerbar, an 886 px chat column and Lucide
icons through `iced_fonts`.
