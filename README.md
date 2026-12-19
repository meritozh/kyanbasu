# Kyanbasu (キャンバス)

Kyanbasu is a macOS design tool in the spirit of Figma. You draw frames, rectangles, ellipses and text on a GPU
canvas. Ask Claude or Codex to edit the open document from the Agent panel, or connect an external MCP client.
The UI and agents share one Rust command layer and undo history. Only one controller can edit at a time.

Status: M0. Axis-aligned shapes, solid and gradient fills, one stroke, corner radius, opacity, one drop shadow,
text (parley layout, own glyph atlas), selection, move, resize, reorder, pan, zoom, undo/redo, `.kyan` save and
open, PNG export. See [docs/architecture.md](docs/architecture.md) for scope and non-goals.

- App shell (toolbar, layers panel, inspector): TSX with [nsh](https://nsh.dev) 0.10.
- Core, renderer, agent server: Rust. The canvas is an nsh `gpuView` drawn with wgpu 30 over Metal.
- Agent interface: [docs/agent-api.md](docs/agent-api.md).

## Prerequisites

- macOS with a Metal GPU.
- `nsh` 0.10.x (the repo pins `>=0.10, <0.11`; tested with 0.10.1).
- Rust 1.96 or newer (parley 0.14 requires it; tested with 1.100.1).
- A sibling [acp-universe](https://github.com/meritozh/acp-universe) checkout at `../acp-universe`
  containing `7de71667d3d2d924fb0b7096090cf04c55cafa51` or later for the Rust path dependencies.
- `apple-ship` for running, signing and packaging.
- An Apple signing identity for `deploy` and `ship`. Check with `apple-ship account`.

Do not upgrade or downgrade nsh, Rust or wgpu to make a build pass; stop and decide first.

## Run and build

```sh
apple-ship dev                                           # signed development session with hot reload
apple-ship deploy --platform macos                       # build, sign and install locally
apple-ship ship --platform macos --channel developer-id  # package, notarize and staple
```

`deploy` writes `target/apple-ship/macos-dev/Kyanbasu.app`. Manifest: `apple-ship.toml`; entitlements:
`packaging/developer-id.entitlements`.

## Test

From the repository root:

```sh
cargo test --workspace                                      # core, render (offscreen Metal), agent end to end
cargo test --manifest-path ext/kyanbasu-native/Cargo.toml   # native glue
nsh check
nsh test                                                    # App.test.tsx, headless
```

The render tests need a GPU adapter; without one they print `SKIP: no GPU adapter`.

## Use the Agent panel

Install and sign in to the CLI you want to use, `claude` (Claude Code) or `codex`.
Kyanbasu starts it on first Send through the Rust acp-universe SDK. The panel needs no Node.js
adapter or global MCP registration. The panel exposes only its private MCP server to the agent.
The Codex panel does not require a specific CLI version. It keeps your configured model, disables
delegation and code mode, and checks the tool configuration before giving Codex control. A failed
check leaves the canvas under your control; incompatibilities with newer Codex releases are fixed
in acp-universe.

1. Open **Agent** in the toolbar if the panel is hidden. Choose **Claude** (default) or **Codex**.
2. Send a request such as “Draw a blue circle below Dusk.” During the turn you can scroll, zoom, select
   nodes and inspect properties. Editing resumes when the turn ends.
3. Review permission requests in the panel. Only calls identified as Kyanbasu's own panel tools qualify
   for automatic approval. Save, open and export files yourself.
4. Press **Stop** in the toolbar or panel to take back control immediately. Unfinished gestures roll back.
   You can undo completed edits. Once cancellation finishes, send another message such as “继续” to resume.

Switching agents while idle clears the conversation. Quitting also ends the session.
The selected model must be available to your account. See the [panel smoke report](docs/reviews/agent-panel-smoke.md)
for CLI verification and crash recovery limitations.

## Connect an external agent

On one MCP connection, call `begin_work` before writing and `end_work` when finished. If the user presses
**Stop**, wait for their instruction before calling `begin_work` again.

```sh
claude mcp add kyanbasu -- /Applications/Kyanbasu.app/Contents/MacOS/Kyanbasu --mcp
```

For a local `deploy`, use `target/apple-ship/macos-dev/Kyanbasu.app/Contents/MacOS/Kyanbasu`. The bridge starts the
app if it is not running. Configs for Claude Code and T3 Code, every tool and command, and the error format are in
[docs/agent-api.md](docs/agent-api.md). A quick check without MCP:

```sh
app="$PWD/target/apple-ship/macos-dev/Kyanbasu.app/Contents/MacOS/Kyanbasu"
"$app" --cli call get_editor_state '{}'
"$app" --cli snapshot preview.png
```

## Layout

```
nsh.json  nsh.lock  apple-ship.toml  packaging/   nsh app manifest, lock, signing config
App.tsx  App.test.tsx  DESIGN.md                  shell root, headless tests, shell design notes
src/panels/{Toolbar,Layers,Inspector,Agent}.tsx   UI panels
src/store/{editor,menu}.ts  src/ui/               signal wiring, File/Edit menu, controls and icons
crates/kyanbasu-core/     document model, Command, Session (the only mutation path), undo, hit-test, tool machine, file I/O, text layout
crates/kyanbasu-render/   wgpu scene renderer, glyph atlas (swash + etagere), offscreen PNG export
crates/kyanbasu-agent/    MCP server on a Unix socket, stdio bridge, CLI client
crates/kyanbasu-acp/      agent panel client, SDK connection lifecycle, permissions and transcript
ext/kyanbasu-native/      nsh native module: Canvas component, `Kyanbasu` TSX module, --mcp / --cli entry
docs/                     architecture.md, agent-api.md, research/ (design proposals)
```

`crates/*` is one Cargo workspace; `ext/kyanbasu-native` has its own workspace and lockfile and links the crates by
path. `crates/kyanbasu-core` has no nsh or wgpu dependency.

## Using the app

Tools: `V` select, `F` frame, `R` rectangle, `O` ellipse, `T` text, `H` hand. `Delete` removes the selection, arrows
nudge 1 pt (10 with Shift), `Esc` cancels a drag, hold `Space` to pan. Scroll pans; Cmd + scroll or pinch zooms. Undo,
redo, open and save are in the File and Edit menus. Edit text content in the inspector (on-canvas text editing is
not in M0).

The app opens with a demo frame, "Dusk".
