# Kyanbasu (キャンバス)

Kyanbasu is a macOS design tool in the spirit of Figma. You draw frames, rectangles, ellipses, vector paths and text,
and place PNG, JPEG and editable SVG artwork on a GPU canvas. Ask Claude or Codex to edit the open document from the
Agent panel, or connect an external MCP client.
The UI and agents share one Rust command layer and undo history. Only one controller can edit at a time.

Status: M1 (`789b345`, [docs/reviews/m1-deferred-live-verify.md](docs/reviews/m1-deferred-live-verify.md)) and M2
(M2a `19c70cd`, M2b `5a9932d`, M2c `1dfca23`, M2d `01a73f5`; live macOS verification and fixes signed off at `b1b6cfa`,
`../acp-universe` at `06f8428`, lockfiles frozen at `fe30f75`;
[docs/reviews/m2-deferred-live-verify.md](docs/reviews/m2-deferred-live-verify.md),
[docs/reviews/m2-live-verify-ab.md](docs/reviews/m2-live-verify-ab.md),
[docs/reviews/m2-live-verify-cd.md](docs/reviews/m2-live-verify-cd.md)) complete and live-verified.
Multi-page documents (ordered pages, per-page backgrounds and persistent ruler guides, cross-page components and
live-instance page-delete guard, global undo/redo with page reveal), shapes, frames and vector paths (pen tool, point
and handle editing, destructive booleans, flatten) with rotation, horizontal and vertical flips (`O(2)` transforms) and
analytic rounded clipping, auto layout (`taffy 0.16.1`: horizontal and vertical flow, wrap, hug/fill/fixed sizing,
min/max constraints, absolute children, canvas reorder with insertion bar), classic frame and instance constraints
(`start`, `end`, `both`, `center`, `scale` with `Cmd` drag bypass), components, Frame-backed component sets / variants,
component properties (`boolean`, `text`, `instance_swap` with single-writer enforcement and 3-tier `PropId` -> `slot_id`
-> `(name, kind)` override transfer) and materialized instances (indexed incremental sync, overrides, selective and full
reset, detach, live-instance delete guard), design tokens / variables and modes (`color`, `number`, `string`, `boolean`
and typed aliases, page and frame/instance mode inheritance, property bindings, undoable detach-on-delete), groups, all
16 W3C blend modes plus container `pass_through` and isolated opacity, solid, linear and radial gradient fills, PNG and
JPEG image paints (`fill`, `fit`, `crop`, `tile`) with off-thread ticketed decode, one stroke (dash patterns, caps,
joins, miter limit), corner radius, opacity, ordered `effects` stacks (up to 16 entries with stable IDs: multiple drop
shadows, analytic and rasterized inner shadows, layer blur, masked background blur), smart guides and snapping
(alignment lines, equal-spacing distance pills, `Cmd` drag bypass), 20 pt GPU rulers and frame layout grids (`uniform`,
`columns`, `rows`), rich text (parley 0.14 layout with grapheme-safe styled spans, bold/italic/underline/strikethrough,
dual-slot monochrome and premultiplied Color Emoji glyph atlas, Parley click/drag/word/line inline selection and IME
sink), single and multi-selection, marquee selection, move, rotated and reflected resize, sibling Z-order (`Bring to
Front` / `Bring Forward` / `Send Backward` / `Send to Back`), align and distribute, `KYAN/1` clipboard copy/cut/paste
(embedded images, cross-document instance auto-detach, plain-text `AutoWidth` paste), clipboard `<svg>` and image paste,
Finder PNG/JPEG/SVG drag-drop, right-click canvas context menu, pan, zoom, undo/redo, `.kyan` v9 save and open (embedded
deduplicated base64 images, migrating M0 v1 through M2c v8), PNG export (with `visual_bounds` node crops and no editor
overlays), SVG export (semantic `<text>`/`<tspan>` or outlined glyph paths with inline PNG color emoji), bounded
editable SVG import, and per-node PNG/SVG export presets with batch export.
See [docs/architecture.md](docs/architecture.md), [docs/m1-architecture.md](docs/m1-architecture.md) and
[docs/m2-architecture.md](docs/m2-architecture.md) for scope and non-goals.

- App shell (toolbar, layers panel, inspector): TSX with [nsh](https://nsh.dev) 0.10.1.
- Core, renderer, agent server: Rust. The canvas is an nsh `gpuView` drawn with wgpu 30 over Metal.
- Agent interface: [docs/agent-api.md](docs/agent-api.md).

## Prerequisites

- macOS with a Metal GPU.
- `nsh` 0.10.1 (`nsh.json` specifies `>=0.10, <0.11`; `nsh-core`, `nsh-gpu` and `nsh-dev` use 0.10.1).
- Rust 1.96 or newer (parley 0.14 requires it; tested with 1.100.1).
- A sibling [acp-universe](https://github.com/meritozh/acp-universe) checkout at `../acp-universe`
  with the ACP v2 interface used by the in-app panel (tested at `82e8dc5`).
- `shipit` for running, signing and packaging.
- An Apple signing identity for local installs and releases. Check with `shipit account list`.

Do not upgrade or downgrade nsh, Rust or wgpu to make a build pass; stop and decide first.

## Run and build

```sh
shipit dev                                                     # signed development session with hot reload
shipit ship --platform macos --channel development --install   # build, sign and install locally
shipit ship --platform macos --channel developer-id            # package, notarize and staple
```

Development builds write `target/shipit/macos-dev/Kyanbasu.app`. Manifest: `shipit.toml`; entitlements:
`packaging/developer-id.entitlements`.

## Test

From the repository root:

```sh
cargo test --workspace                                      # core, render (offscreen Metal), agent end to end
cargo test --manifest-path ext/kyanbasu-native/Cargo.toml   # native glue
nsh check
nsh test                                                    # App.test.tsx and tests/ImeProbe.test.tsx, headless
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

For a local development build, use `target/shipit/macos-dev/Kyanbasu.app/Contents/MacOS/Kyanbasu`. The bridge starts the
app if it is not running. Configs for Claude Code and T3 Code, every tool and command, and the error format are in
[docs/agent-api.md](docs/agent-api.md). A quick check without MCP:

```sh
app="$PWD/target/shipit/macos-dev/Kyanbasu.app/Contents/MacOS/Kyanbasu"
"$app" --cli call get_editor_state '{}'
"$app" --cli snapshot preview.png
```

## Layout

```
nsh.json  nsh.lock  shipit.toml  packaging/       nsh app manifest, lock, signing config
App.tsx  App.test.tsx  DESIGN.md                  shell root, headless tests, shell design notes
src/panels/{Toolbar,Layers,Inspector,Variables,Variants,Agent}.tsx   UI panels
src/store/{editor,inline,menu,focus,context_menu}.ts  src/ui/        signals, inline text coalescing, focus-aware menus, context menu, controls and icons
crates/kyanbasu-core/     document model, pages, Command, Session (the only mutation path), undo, hit-test, tool machine, Taffy auto layout, classic constraints, snapping and guides, indexed components, component sets/variants, variables/modes, KYAN/1 clipboard, file I/O, images, rich text layout, SVG export/import, export presets
crates/kyanbasu-render/   wgpu scene renderer (SDF, lyon 4x MSAA paths, effect layers, hybrid inner shadows, W3C blend modes, mipmapped images, GPU rulers and layout grids), dual-slot R8 + premultiplied Rgba8 Color Emoji glyph atlas (swash + etagere), offscreen PNG export and SVG glyph outliner
crates/kyanbasu-agent/    MCP server on a Unix socket, batch exporter, stdio bridge, CLI client
crates/kyanbasu-acp/      agent panel client, SDK connection lifecycle, permissions and transcript
ext/kyanbasu-native/      nsh native module: Canvas component, `Kyanbasu` TSX module, --mcp / --cli entry
docs/                     architecture.md, m1-architecture.md, m2-architecture.md, agent-api.md, agent-panel.md, reviews/, research/
```

`crates/*` is one Cargo workspace; `ext/kyanbasu-native` has its own workspace and lockfile and links the crates by
path. `crates/kyanbasu-core` has no nsh or wgpu dependency.

## Using the app

Tools: `V` select, `F` frame, `R` rectangle, `O` ellipse, `P` pen, `T` text, `H` hand. With Pen (`P`), click to place
corners, drag to pull symmetric cubic handles (`Alt` breaks symmetry), click the first anchor to close, press `Enter`
or `Esc` to finish, and use `Cmd+Z` / `Shift+Cmd+Z` for per-anchor undo/redo; double-click a selected path to drag
anchors or handle knobs (`Delete` removes a selected anchor, `Esc` cancels a drag or exits). Click with `T` or
double-click a text node to edit text inline on the canvas (click/drag, double-click a word or triple-click a line to
select, use `Cmd+B` / `Cmd+I` / `Cmd+U` or Inspector **Typography** to format a selected range or whole text nodes,
`Esc` reverts, clicking outside commits one undo entry), or edit `Content` in the inspector when idle. Drag empty
canvas (or ≥ 2 pt on an unselected root frame with children) to marquee-select (`Shift` adds). Drag outside a selection
corner to rotate (`Shift` snaps to 15°). `Cmd+G` groups, `Shift+Cmd+G` ungroups, double-click enters a group one level
and `Cmd+click` selects the deepest node. On the canvas, `Cmd+A` selects siblings or roots, `Cmd+X` / `Cmd+C` / `Cmd+V`
/ `Cmd+D` cut, copy, paste and duplicate on the canvas (nodes with embedded images, raw `<svg>` XML, local
PNG/JPEG/SVG files, clipboard images or plain text, while focused text inputs keep native editing), `Opt+Cmd+]` /
`Cmd+]` / `Cmd+[` / `Opt+Cmd+[` reorder siblings in Z-order, `Alt+A/H/D/W/V/S` aligns left/center/right/top/middle/bottom,
and `Alt+Shift+H/V` distributes horizontally or vertically. Drop PNG, JPEG or SVG files from Finder onto the canvas to
place them at the pointer, or right-click the canvas for `Paste Here`, `Z-Order`, group and component actions.
`Shift+H` and `Shift+V` flip the selection horizontally or vertically. Hold `Cmd` during a move or resize drag to
bypass snapping and classic constraints. Use **View** to toggle `Rulers` (`Shift+R`), `Layout Grids` (`Ctrl+G`),
`Snap to Geometry`, `Smart Guides` and `Snap to Grids` (available to viewers while an agent controls editing); when
rulers are shown, drag from the 20 pt top or left ruler strip onto the canvas to place a persistent page guide, drag a
guide with `V` to reposition it, or release it over a ruler strip to delete it. `Delete` removes the selection, arrows
nudge 1 pt (10 with Shift), `Esc` cancels a drag, hold `Space` to pan. Scroll pans; Cmd + scroll or pinch zooms. Undo,
redo, open, save, SVG export (`File -> Export SVG…`), SVG and image import (`Insert -> SVG…`, `Insert -> Image…`),
boolean (`Union`, `Subtract`, `Intersect`, `Exclude`), `Flatten`, blend modes, effect stacks (`Drop Shadow`,
`Inner Shadow`, `Layer Blur`, `Background Blur`), frame `Layout Grids` (`Uniform`, `Columns`, `Rows`), child
`Constraints` (`Start`, `End`, `Both`, `Center`, `Scale`), per-node `Export` presets (`PNG` / `SVG`, scale `0.5–8×`,
suffix, `Outline text`, `Export…`) and arrange actions are in the File, Edit, View, Insert and Arrange menus and the
inspector.

Use **Pages** above Layers to switch, add, double-click (or click Rename) to rename, reorder, duplicate or delete pages.
With nothing selected, edit the active page's **Background** colour and collection **Modes** in the Inspector. Open
**Variables** in the toolbar to manage variable collections, modes (such as Light and Dark) and typed `Color`, `Number`,
`String` and `Boolean` tokens or same-type aliases. On a selected frame or instance, override **Modes** locally (`Auto
(inherited)` or an explicit mode), and bind node properties under **Variable bindings** (direct edits unbind that
target; deleting an in-use variable or collection detaches bindings with their last resolved values and supports undo).

In the Inspector, add or remove **Auto Layout** on a frame or instance (direction, gap, padding, primary and counter alignment
including space-between, wrap and counter gap) and set child sizing (`Fixed`, `Hug`, `Fill`), `Auto` or `Absolute`
positioning, and min/max width and height limits. Drag an in-flow child on the canvas to preview the accent insertion
bar and reorder on release, or drag outside the frame to move it to the page root with its world orientation
preserved (`Esc` cancels).

Use **Insert → Create Component** (`Opt+Cmd+K`, nsh `alt+cmd+k`) to promote a frame or standalone instance, or wrap selected layers.
Select two or more unlocked main components and use **Insert → Combine as Variants** (or **Combine as Variants** in the
Inspector or context menu) to wrap them in an Auto Layout **Component Set**, edit variant axes, child tuples and default
variant, and expose **Component Properties** (`Boolean`, `Text`, `InstanceSwap`) on a set or standalone main (binding
descendant visibility, text content or nested instance component and optional **Slot ID**s under **Component slot**).
Edit a main's or set's Description in the Inspector. **Insert → Create Instance** uses the selected main, or click
**Insert** beside any main or component set (inserting its default variant, with its page badge) in the Components list
below Layers to place a copy at the viewport center. On a selected instance, switch variant axes or combinations under
**Variant** (transferring overrides across `PropId` -> `slot_id` -> unambiguous `(name, kind)` and showing unmapped keys)
and edit or **Reset Properties** under **Properties**.
The Insert and context menus also offer **Go to Main Component**, **Reset Overrides** for the selected instance or subtree,
and **Detach Instance** for an instance root. The Inspector can detach the owning instance from a descendant.
Same-page Go to Main and context Copy remain available while an agent controls editing; cross-page Go to Main switches pages and therefore requires edit control.

The app opens with a demo frame, "Dusk".
