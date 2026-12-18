# Kyanbasu (キャンバス)

Kyanbasu is a macOS design tool in the spirit of Figma. You draw frames, rectangles, ellipses and text on a GPU
canvas. An AI agent can do the same through MCP, on the same open document. The UI and the agent share one Rust
command layer, so anything you can do by hand an agent can do, and each sees the other's edits live.

Status: M0. Axis-aligned shapes, solid and gradient fills, one stroke, corner radius, opacity, one drop shadow,
text (parley layout, own glyph atlas), selection, move, resize, reorder, pan, zoom, undo/redo, `.kyan` save and
open, PNG export. See [docs/architecture.md](docs/architecture.md) for scope and non-goals.

- App shell (toolbar, layers panel, inspector): TSX with [nsh](https://nsh.dev) 0.10.
- Core, renderer, agent server: Rust. The canvas is an nsh `gpuView` drawn with wgpu 30 over Metal.
- Agent interface: [docs/agent-api.md](docs/agent-api.md).

## Prerequisites

- macOS with a Metal GPU.
- `nsh` 0.10.x (the repo pins `>=0.10, <0.11`; tested with 0.10.0).
- Rust 1.96 or newer (parley 0.14 requires it; tested with 1.100.1).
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

## Connect an agent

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
src/panels/{Toolbar,Layers,Inspector}.tsx         UI panels
src/store/{editor,menu}.ts  src/ui/               signal wiring, File/Edit menu, controls and icons
crates/kyanbasu-core/     document model, Command, Session (the only mutation path), undo, hit-test, tool machine, file I/O, text layout
crates/kyanbasu-render/   wgpu scene renderer, glyph atlas (swash + etagere), offscreen PNG export
crates/kyanbasu-agent/    MCP server on a Unix socket, stdio bridge, CLI client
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
