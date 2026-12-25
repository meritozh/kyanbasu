# Kyanbasu (キャンバス) — Architecture decision record, M0, M1 (M1a–M1d) and M2 (M2a–M2d)

Status: M0 as built (`9be75f5`), M1a as built (`2e27a83`), M1b as built (`fe73904`), M1c as built (`bc56356`), M1d as built (`b0f80a5`), M1 live desktop verification and fixes signed off (`789b345`, [reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md)), M2a as built (`19c70cd`), M2b as built (`5a9932d`), M2c as built (`1dfca23`), M2d as built (`01a73f5`), and M2 live desktop verification and fixes signed off (`b1b6cfa`, `../acp-universe` at `06f8428`, lockfiles frozen at `fe30f75`; [reviews/m2-deferred-live-verify.md](reviews/m2-deferred-live-verify.md), [reviews/m2-live-verify-ab.md](reviews/m2-live-verify-ab.md), [reviews/m2-live-verify-cd.md](reviews/m2-live-verify-cd.md)). Sections 0–7 record the M0 design and findings; §§8–11 document M1a, M1b, M1c and M1d as built against the [M1 architecture decision record](m1-architecture.md); §12 records the post-M1 live GUI verification, defects fixed, and final gate state; §§13–16 document M2a, M2b, M2c and M2d as built against the [M2 architecture decision record](m2-architecture.md); §17 records the post-M2 live desktop GUI verification, defects fixed, final gate counts and 10k timings, and host/driver scope. Agent tool reference: [agent-api.md](agent-api.md). Run and layout: [../README.md](../README.md).

Original status: accepted for M0. Sources: three council proposals (`docs/research/explore-opus.md`, `explore-astra.md`,
`explore-carbon.md`). Each claim below that rests on nsh internals is cited in those files against the installed
0.10.1 crates at `~/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/` (abbreviated `REG`). nsh agent docs:
`~/Develop/stranger/.agents/skills/nsh/` (SKILL.md, references/mixed.md, tsx.md, rust.md, tooling.md, rust-testing.md).

## 0. Goal, non-goals, invariants

**M0 goal (acceptance story).** A user or an agent builds a frame containing a rounded rectangle, an ellipse and a
text node. Either side inspects and edits the same stable nodes. The user can select, move, resize, reorder, pan and
zoom, undo/redo, save and reopen. An agent can export the canvas or one subtree to PNG. Styling: solid fills and
2+-stop linear gradients, one stroke (inside/center/outside), corner radius, opacity, one drop shadow. Shell: toolbar,
layers panel, inspector. Every edit done through the UI is visible to the agent, and the reverse.

**Non-goals for M0** (each is a later milestone; the schema `version` gate makes them additive):
rotation (all geometry is axis-aligned), pen/path tool and boolean ops, inline on-canvas text editing (text content is
edited in the inspector; the native-input overlay over the gpuView is M1), marquee selection, multi-page, components,
auto-layout, images, layer blur, drop shadows on text, the multi-pass mask+blur effect graph, colour emoji, MCP
resource notifications, Streamable HTTP transport, multi-window, collaboration/CRDT, App Sandbox.

**Invariants (non-negotiable).**
1. TSX, canvas input, keyboard shortcuts, menus, MCP and CLI submit edits via `kyanbasu-core::Session::dispatch`.
   Only Session methods can transfer control. Both paths use the same locked transaction and snapshot publication.
   TSX holds no document or editor state of its own beyond transient text in an input field before commit.
2. Queries expose editor state, including the current controller. Control changes use a private command
   excluded from JSON and MCP schemas.
3. The renderer only reads immutable snapshots. It never mutates and never holds a lock across `render`.
4. Never bump or downgrade nsh, wgpu, Rust toolchain or apple-ship. `nsh.json` pins `"nsh": ">=0.10, <0.11"`;
   Rust deps use `nsh-core = "0.10.1"` / `nsh-gpu = "0.10.1"` (caret). If a crate does not resolve to the single
   `wgpu 30.x` that nsh-gpu uses, stop and report instead of upgrading anything.

## 1. Where the council agreed (adopted as-is)

| Topic | Agreed decision |
|---|---|
| State → renderer | No document data through gpuView JSON props. Publish an immutable `Arc<RenderSnapshot>` into an `ArcSwap`, call every registered `GpuWaker::wake()` after the publish, outside locks. `render()` does one `load_full()` and holds that Arc for the whole frame. `animating()` returns false when idle. Waker is re-registered on every `prepare` (a fresh one per mount). |
| Pixels | Camera lives in **points**. `pixel = point × frame.scale()`; never the window's backing scale (the 4096-px `MAX_SIDE` cap can lower `frame.scale()`). Output premultiplied sRGB, blend `One, OneMinusSrcAlpha`, clear the target, rebuild pipelines when `frame.format()` changes (Bgra8Unorm on the macOS IOSurface, Rgba8Unorm in readback/offscreen). |
| Shapes | Own analytic renderer: instanced quads with SDF coverage for rect / rounded rect (4 radii) / ellipse, fwidth AA, stroke as inner/outer coverage difference, linear gradients evaluated per fragment, rectangular frame clip via scissor. |
| Hit-testing & tools | Pure Rust in core, CPU, against document geometry: handles first (screen-space radius ÷ zoom), then reverse paint order honouring clip, visibility and lock. Tool state machine in core, driven by a serializable `InputEvent`, so tests and agents can drive it. |
| Offscreen | PNG export and tests render on a **private, lazily created wgpu device** (pollster), not through the live view (hidden views do not render). Same renderer code as the live view, driven through the public `GpuContext::new` + `GpuFrame::new(GpuFrameParts::new(..))`. Readback rows padded to 256 B, un-premultiply, encode with `png`. |
| Agent transport | In-app MCP server (rmcp) on a user-only **Unix socket**; stdio MCP clients reach it through a stdio↔socket bridge. Change observation by polling a monotonic change log. `export_png` returns MCP image content. |
| Undo | One undo entry per atomic batch; a drag/resize/scrub is one gesture → one entry; camera, selection, hover, tool are not in history. Batches are atomic: any failing command leaves the document unchanged and the error names the command index. |
| TSX bridge | Rust owns everything; TSX reads granular read-only signal projections (layer rows, selection, inspector, history, tool/camera, doc meta) and writes only through `Kyanbasu.dispatch`. Engine-thread drain task (`spawn`) feeds signals from a tokio unbounded channel (biblio precedent `~/Develop/biblio/crates/biblio-ui/src/runtime.rs:143-158`), compare-before-set. Layers panel uses the virtualized `List` keyed by node id. |
| Panic safety | `renderer.render` is called without `catch_unwind` in nsh (one panic kills every GPU view of the surface). Wrap the body of `CanvasRenderer::render` in `catch_unwind` and draw an error colour. Never set `panic = "abort"` in the app's profiles. |
| Distribution | `apple-ship dev` / `apple-ship deploy --platform macos` / `apple-ship ship --platform macos --channel developer-id`, manifest `apple-ship.toml` like `~/Develop/omnia/apple-ship.toml`. Unsandboxed Developer-ID build (no socket entitlement needed). |

## 2. Disagreements settled

### 2.1 Who owns state, and how agent writes are serialized
- Opus: `Send` `Session { Mutex<Editor>, ArcSwap<RenderSnapshot>, wakers, subscribers }`, called directly from any thread.
- Astra: a dedicated actor thread with a bounded queue.
- Carbon: forward every agent request to an `nsh_core::spawn` loop on the engine thread.

**Decision: Opus's `Session` with a short `Mutex<Editor>`.** The mandated agent E2E test runs under plain `cargo test`
with no nsh engine thread, which rules out Carbon's engine-thread owner. TSX `dispatch` is a synchronous nsh call, and
a direct mutex keeps it synchronous with no reply plumbing, which Astra's actor would need. The mutex gives the same
total order an actor would. Critical sections are short: apply the commands, build the snapshot, publish. Reads by
agents and the renderer use the published snapshot and do not take the lock.

**Exclusive control.** The [agent panel decision record](agent-panel.md) defines the transitions.
`EditorState.control` starts at User and survives Open and New. The dispatch gate runs under the writer
lock before revision checks. Reads, including inline PNG exports, remain available to everyone.

- An agent needs control for every dispatch, including camera changes and simulated input, and for
  PNG exports to a path. Without control it gets `not_in_control` or `agent_working` with the current agent.
- While an agent controls the editor, user commands may change the camera, viewport, hover, selection
  and layer expansion. Save works between gestures. Edits, tool changes, history, Open, New and explicit
  gesture cancellation return `agent_working`. Viewer input lowers to hover, click selection and wheel or
  pinch navigation. It leaves the agent's input state untouched and the canvas uses the default cursor.
- An open user gesture blocks acquisition with `busy`. Within user control, UI and canvas edits cannot
  join each other's gestures. Escape can cancel an inspector scrub. A repeat press by the drag owner
  cancels the unfinished drag and hit-tests against the restored scene.
- Release, external disconnect and Stop cancel the agent's unfinished gesture and return control in one publication.
  Cancellation restores the document and any pan's starting camera. Already committed edits stay undoable.
  Each change of controller clears transient input so held keys cannot carry over to the next controller.
  Stop records the revoked id privately. Its writes return `stopped_by_user` until control is reacquired.

### 2.2 Text on wgpu 30
- Opus: own R8 glyph atlas (swash + etagere) inside the same instance stream.
- Astra: glyphon 0.12, with one pooled `TextRenderer` per contiguous text run.
- Carbon: vello 0.12 + parley, glyphs drawn as vector outlines.

**Decision (revised 2026-12-19, user's choice): text layout uses parley 0.14 in core; glyphs are drawn from our own
atlas (swash 0.2.11 + etagere 0.3) in render. glyphon and cosmic-text are not used.**
- **Why parley.** The user chose it. It covers rich text with styled spans (`RangedBuilder`/`TreeBuilder`), shaping
  through HarfRust, ICU segmentation, bidi, alignment and system font fallback (fontique over CoreText). It also has
  the cursor and selection geometry that inline text editing will need later. It is CPU only and does not depend on
  wgpu, so it lives in `kyanbasu-core`.
- **Why the rasterizer changes too.** glyphon's `TextArea` takes a `cosmic_text::Buffer`
  (`glyphon-0.12.0/src/lib.rs:109-111`), so it cannot draw parley layouts. vello stays rejected: it is alpha software, it
  writes un-premultiplied Rgba8Unorm through a storage texture that needs an extra premultiplying blit, and it locks
  every wgpu major. parley changes none of that. The atlas is
  Opus's option A (`docs/research/explore-opus.md:137-144`) with parley as the shaper instead of cosmic-text.
- **Verified 2026-12-19** in a scratch crate on rustc 1.100.1 (parley 0.14 needs Rust 1.96 or newer):
  - parley 0.14.0 and swash 0.2.11 resolve together. Both use skrifa 0.50.0; parley also pulls harfrust 0.16.2 and
    fontique 0.14.0. No text crate depends on wgpu.
  - `FontContext: Send`, `LayoutContext<[u8;4]>: Send` and `Layout<[u8;4]>: Send + Sync` all compile.
  - A string mixing Latin, CJK, kana and Hebrew laid out with system fallback (Helvetica, PingFang SC, Lucida
    Grande). swash rasterized every non-space glyph to a non-empty alpha mask.
  - swash takes i16 coords: `run.normalized_coords().iter().map(|c| c.to_bits())`.
- **Layout (core).** `TextService { font_cx: parley::FontContext, layout_cx: parley::LayoutContext<Brush> }` lives behind
  a Mutex in core.
  - Lay out in document points: `layout_cx.ranged_builder(&mut font_cx, text, 1.0, false)`, with display scale 1.0
    and quantize off. Line breaks and bounds must never change with zoom or HiDPI scale.
  - Fixed and AutoHeight sizing call `break_all_lines(Some(width))`; AutoWidth calls `break_all_lines(None)`. Then
    `align(..)`.
  - Cache the `Layout` by (content, style, width). Its bounds and line metrics feed hit-test, `node()` and the
    inspector.
- **Snapshot.** Core flattens each laid-out text node into `TextRun`s in the display list:
  - a font key (blob id plus face index), resolved through a shared `FontRegistry` of `Arc` font bytes, so the
    renderer can build a `swash::FontRef` without parley;
  - font size, normalized coords as i16, synthesis (embolden/skew), and colour and opacity;
  - glyphs as (id, x, y) in node-local points.

  The renderer depends on swash and etagere only, not parley.
- **Raster (render).**
  - swash `ScaleContext` with `Source::Outline` renders `Format::Alpha` masks at `font_size × zoom × frame.scale()`.
    Sizes are quantized to buckets, with 4 horizontal subpixel bins.
  - The atlas is an `R8Unorm` texture packed by an etagere `AtlasAllocator`. Eviction is LRU by frame generation; the
    atlas grows or flushes when full.
  - Glyph quads are a `glyph` instance kind in the same painter-ordered instance stream as shapes, so text and
    shapes keep exact z-order and no per-run renderer pool is needed. Coverage blends in premultiplied sRGB, like
    shapes. Text clip is the ancestor frame's scissor rect.
  - Raster is capped at 256 px/em. Above the cap glyphs are drawn as scaled bitmaps, which look soft at extreme zoom;
    that is accepted for M0. During a pinch the nearest bucket is reused, and glyphs are re-rasterized when the
    gesture ends.
  - Colour emoji are out of M0, as in §0.
- **Fonts and determinism.** Tests register a fixed font file with
  `font_cx.collection.register_fonts(Blob::new(Arc::new(bytes)), None)` (`fontique-0.14.0/src/collection/mod.rs:217`)
  and select it by family name. Prefer an OFL font committed under `assets/fonts/`, for example Inter plus a Noto Sans
  JP subset, if one can be obtained offline. Otherwise use named macOS system fonts and keep glyph assertions tolerant.
- **Later.** Glyph outlines above the raster cap (swash or skrifa outlines through lyon, or SDF), colour emoji in an
  RGBA atlas, and inline editing on parley's cursor and selection API.

### 2.3 Drop shadow
**Decision:**
- **Rect / rounded rect / frame:** an analytic Gaussian (erf closed form, with the standard rounded-corner
  approximation), emitted as a `shadow` instance just before its node, in the same pass.
- **Ellipse:** the same analytic path, using the ellipse SDF softened by sigma, an approximation that is accepted for M0.
- **Text:** no shadows.
- **Later:** the general offscreen mask + separable-blur effect graph (Opus and Carbon) is M1. It reuses the pass
  structure that the renderer must already have: scene pass, then overlay pass.

### 2.4 Canvas host and input
Astra wanted TSX handlers on `gpuView` forwarding to Rust. Opus and Carbon wanted a Rust `#[component]`.

**Decision: a Rust `#[component] Canvas` exported by `kyanbasu-native`, used from TSX as
`<Canvas class="flex-1" />`.**
- **Component.** It builds `gpu_view().renderer(move || CanvasRenderer::new(session.clone(), fonts.clone()))` and
  attaches `.focusable(true)`, touch/responder drag handlers (`claim_touches` / `on_touch`), `on_mouse_move`,
  `on_wheel`, `on_pinch`, `on_key_down`/`on_key_up` and a reactive `.cursor(..)`.
- **Never attach `on_press`.** Carbon found it blocks pointer-to-keyboard focus on focusable views. Click count comes
  from `on_press_down`.
- **Routing.** Each handler converts the nsh event into a core `InputEvent` and calls
  `session.dispatch(Origin::Input, [Command::Input { event }])`.
- **Fallback, decided in advance.** If a Rust component's gpu_view or its handlers misbehave in the mixed host, switch
  to the TSX `gpuView("kyanbasu/canvas")` registered with `registry.gpu_renderer`, with TSX handlers calling
  `Kyanbasu.input(event)`. That reaches the same `Command::Input`, so nothing in core changes.
- **Coordinates.** Event positions are view-local points, y down.
- **Wheel.** Points-mode wheel pans. Cmd or Ctrl + wheel zooms about the cursor.
- **Pinch.** Zooms about its position by `(1 + delta)`. Zoom is clamped to [0.02, 256]. The anchored-zoom formula:
  `world = (p − t)/z`, `z′ = clamp(z(1+δ))`, `t′ = p − world·z′`.
- **Modifiers.** Responder modifiers are frozen at press time. Mid-drag Shift is read from the live modifier state
  updated by `on_mouse_move` and key events.
- **Viewport size.** The component reports it with `Command::SetViewportSize`.

**Implemented path.** The mixed host mounts the Rust `Canvas` directly. On macOS, touch start precedes
press-down. Press-down supplies the single pointer down with its click count, and captured touches supply
move, up and cancel. Set `KYANBASU_DEBUG_INPUT=1` for event and layout logs. A bounded development launch
with synthetic AppKit input confirmed touch, key, wheel and pinch delivery through this path.

### 2.5 Agent transport details
- Carbon adds Streamable HTTP plus a bearer-token file. **Rejected for M0.**
- Astra wants a separate helper binary. **Rejected:** apple-ship bundling/signing of a second executable is
  unestablished.
- **Decision: same-binary bridge, stranger pattern.**
  - **Entry.** `#[native_module]` runs before AppKit (`~/Develop/stranger/ext/stranger-native/src/lib.rs:28-34`,
    `cli.rs:25-37`). If argv contains `--mcp`, it runs the bridge; if it contains `--cli <subcommand>`, it runs the
    CLI. Then it `exit`s.
  - **Bridge.** A pure byte pipe stdin/stdout ↔ socket: both sides are newline-delimited JSON-RPC. If the socket is
    absent, it runs `open -b dev.kyanbasu.app` and waits for the socket with a timeout. It fails clearly, with stderr
    diagnostics and stdout reserved for protocol bytes.
  - **Server.** rmcp **3.16.0** (the version Opus's probe compiled together with nsh-gpu 0.10; it is in the local
    registry; Astra's 1.8.0 citation is older). Features `server`, `transport-io`, `transport-async-rw` (plus `client`
    for tests). It runs on its own `std::thread` with its own tokio runtime, started once through a `OnceLock`, so TSX
    hot reload does not restart it.
  - **Socket.** `~/Library/Application Support/dev.kyanbasu.app/agent.sock`: dir 0700, socket 0600, peer-UID check.
    The path can be overridden by `KYANBASU_AGENT_SOCKET`, which tests use. A stale socket is unlinked only after a
    failed connect.
  - **Registration.** `claude mcp add kyanbasu -- /Applications/Kyanbasu.app/Contents/MacOS/Kyanbasu --mcp`; the same
    command form works for Codex and T3.

### 2.6 IDs
**Decision: client-supplied ids, no temp-id map.** `create_node` takes an optional `id` matching
`^[A-Za-z0-9_-]{1,64}$` that must be unique in the document. An absent id is generated as `n<counter>` from the
persisted `next_id`. Ids are never reused. A batch can reference ids it created earlier in the same batch. This is one
mechanism, not two.

### 2.7 Store and undo representation
**Decision: flat node map, with undo by node-version swap (Carbon's scheme).**
- **Document.** `{ version: 1, id, name, next_id, roots: Vec<NodeId>, nodes: HashMap<NodeId, Arc<Node>> }`. Only
  Frames own `children: Vec<NodeId>`. `parent` is stored and validated: unique ids, one parent, no cycles, reachable,
  finite numbers, sizes ≥ 0.01.
- **Undo.** An undo entry is `{label, origin, changes: Vec<(NodeId, before: Option<Arc<Node>>, after: Option<Arc<Node>>)>, roots_before/after}`.
  Undo swaps in `before`; redo swaps in `after`. There is no inverse arithmetic, so nothing drifts, and memory is
  O(changed nodes).
- **Map type.** M0 uses a plain `HashMap<NodeId, Arc<Node>>`, cloned per publish: O(N) refcount copies. It sits behind
  a `NodeStore` type so `imbl` can replace it if the 10k-node bench exceeds budget.
- **Display list.** Core builds the `RenderSnapshot` display list (painter's order, world rects, clip rects, paints,
  text layout refs, overlays) in O(N) per commit. Budget: ≤ 2 ms at 10k nodes in release. Incremental rebuild comes
  only if measured.

## 3. Chosen architecture

### 3.1 Repository layout

```
kyanbasu/
  nsh.json                 # name "Kyanbasu", id "dev.kyanbasu.app", "nsh": ">=0.10, <0.11", deps { "kyanbasu-native": { "path": "ext/kyanbasu-native" } }
  nsh.lock  apple-ship.toml  packaging/developer-id.entitlements (copy shape from ~/Develop/omnia)
  App.tsx  App.test.tsx  tsconfig.json  src/ui/  src/panels/{Toolbar,Layers,Inspector}.tsx  src/store/editor.ts
  Cargo.toml               # virtual workspace: members = ["crates/*"], exclude = ["ext"]
  crates/kyanbasu-core/    # NO nsh, NO wgpu. model, Command, Session, undo, log, file I/O, camera, hit-test, tools, text layout (parley 0.14), font registry, projections
  crates/kyanbasu-render/  # nsh-gpu 0.10 (uses nsh_gpu::wgpu — no separate wgpu dep), swash 0.2.11, etagere 0.3, png, pollster. SceneRenderer, CanvasRenderer: GpuRenderer, Offscreen
  crates/kyanbasu-agent/   # rmcp 3.16 server (tools below), unix listener, stdio bridge, CLI client
  ext/kyanbasu-native/     # template's standalone crate ([workspace] kept). #[native_module]: Canvas component, Kyanbasu module, --mcp/--cli switch. Path deps ../../crates/*
  docs/architecture.md  docs/research/*.md
```

**Workspace gate passed on 2026-12-20** with nsh 0.10.1 and rustc 1.100.1. The root virtual workspace includes
`crates/*` and excludes `ext`. The native crate keeps its own `[workspace]` and links core and render through
`../../crates/` paths. All four commands below passed. The headless TSX test read the default document name
from core and the offscreen format from render through `Kyanbasu.placeholder()`. This verifies linkage only.
Both Cargo workspaces resolve a single `wgpu 30.0.2` through `nsh-gpu 0.10.1`. Keep both Cargo lockfiles and
`nsh.lock` under version control. The layout above includes the planned M0 features beyond these stubs.

`apple-ship deploy --platform macos --no-launch` built and signed the development bundle at
`target/apple-ship/macos-dev/Kyanbasu.app`. Its signature passed `codesign --verify --strict`.
The scaffold check did not launch the app or exercise the GPU.

**Verification commands (every node must leave all green):**

```sh
cargo test --workspace                                  # repo root: core, render (offscreen GPU), agent (E2E)
cargo test --manifest-path ext/kyanbasu-native/Cargo.toml   # glue crate (may have few tests)
nsh check
nsh test                                                # App.test.tsx, headless
```

### 3.2 Core (`kyanbasu-core`)

**Model.**
- `NodeKind = Frame{children, clip_content} | Rectangle | Ellipse | Text{content, font_family, font_size, font_weight, line_height, letter_spacing, align, sizing: Fixed|AutoWidth|AutoHeight}`.
- Common fields:
  - geometry: `x, y, width, height` (f64, parent-relative), `corner_radius: [f32;4]` (Rectangle and Frame)
  - flags: `opacity, visible, locked, name, rev`
  - `fills: Vec<Paint>` with `Paint = Solid{color:"#rrggbbaa"} | LinearGradient{from:[f32;2], to:[f32;2] (node-relative 0..1), stops:[{offset,color}]}`
  - `stroke: Option<Stroke{paint, width, align: Inside|Center|Outside}>`
  - `shadow: Option<DropShadow{color, x, y, blur, spread, visible}>`

**Commands.** One `Command` enum, `#[derive(Serialize, Deserialize, JsonSchema)]` with
`#[serde(tag = "type", rename_all = "snake_case")]`. It is shared by TSX, input, MCP and the CLI. JSON Schema comes
from `schemars`.

| Group | Commands |
|---|---|
| Document | `create_node{id?, parent?, index?, node: NodeInit}`, `delete_nodes{ids}`, `update_node{id, patch: NodePatch}` (`patch` is all-optional fields), `edit_paint{id, edit: PaintEdit}`, `move_nodes{ids, parent?, index?, preserve_world: bool}` (reparent and reorder), `duplicate_nodes{ids}`, `set_document_name{name}` |
| Editor (not undoable) | `set_selection{ids, mode: replace\|add\|toggle}`, `set_hover{id?}`, `set_tool{tool: select\|frame\|rectangle\|ellipse\|text\|hand}`, `set_camera{x, y, zoom}`, `zoom_to_fit{ids?}`, `set_viewport_size{width, height}`, `set_layer_expanded{ids, expanded}` |
| Gesture | `begin_gesture{label}`, `commit_gesture`, `cancel_gesture`. Document commands dispatched by the gesture's own origin while it is open apply live and publish, but collapse into one undo entry on commit. Cancel restores the pre-gesture versions. |
| Input | `input{event: InputEvent}` with `InputEvent = PointerDown{x, y, clicks, modifiers} \| PointerMove{x, y, modifiers} \| PointerUp{x, y} \| PointerCancel \| Hover{x, y} \| Wheel{x, y, dx, dy, mode, modifiers} \| Pinch{x, y, delta, phase} \| Key{key, down, modifiers}`, all in view points. The tool machine lowers input to gestures and document or editor commands. |
| History and file | `undo`, `redo`, `new_document`, `open{path}`, `save{path?}`. These are standalone: a batch containing them must contain nothing else. |

**Dispatch.**
- Signature: `Session::dispatch(origin: Origin, cmds: Vec<Command>, expected_rev: Option<u64>) -> Result<DispatchOk, DispatchError>`,
  where `Origin = Ui | Input | Agent{client}`.
- `DispatchOk{rev, seq, created_ids, changed_ids}`.
- `DispatchError{index, kind: NotFound|Locked|InvalidParent|DuplicateId|Validation{path}|StaleRevision|Busy{gesture_label}|AgentWorking{agent}|NotInControl|StoppedByUser|UserOnly|NoActiveGesture|Io|NotImplemented, message}`, serialized in snake_case (`"stale_revision"`, `{"busy":{"gesture_label":"…"}}`).
- A batch with unchanged document, editor state, metadata and history returns the current `rev` and `seq`
  without publishing a snapshot, logging, notifying subscribers or waking renderers.
- Each publication advances `seq`, including editor-only changes. The 4096-entry ring records
  `{seq, rev, origin, label, changed_ids}` except for batches consisting only of hover events,
  `SetHover` or pointer motion without a drag. `changes_since` returns the latest published `seq`.
  It requests resync only for a future cursor or one older than the last evicted entry. Hover gaps are safe.

**Session.** `Session: Send + Sync` holds `Mutex<Editor>`, `ArcSwap<RenderSnapshot>`, a waker registry and change
subscribers.
- **Waker registry.** `register_waker(key, Box<dyn Fn() + Send + Sync>)` / `unregister(key)`. Core has no nsh
  dependency, so the renderer wraps `GpuWaker`.
- **Subscribers.** `subscribe() -> UnboundedReceiver<Changed{seq, kinds}>`, with closed senders pruned.

**Snapshot.** `RenderSnapshot{rev, seq, camera, viewport, display_list, overlay{hover, selection bounds, handles, creation preview}, background}`.

**Queries** (pure functions on the snapshot or editor; MCP and TSX use the same ones):
- `document_tree(depth?)`, `query_nodes(filter)`, `node(id)` (props plus world bounds plus text metrics), `editor_state()`
- `hit_test(point, space)`
- projections: `layer_rows()`, `inspector()`, `history()`, `tool_camera()`, `doc_meta()`

**File.** Pretty, deterministic, nested-tree JSON: `{"format":"kyanbasu","version":1,"document":{…,"children":[…]}}`,
extension `.kyan`.
- Save writes a temp sibling file, then renames it over the target.
- Open loads into staging, validates, then swaps; it bumps the generation and clears undo and selection.
- An unknown `version` is rejected.

### 3.3 Render (`kyanbasu-render`)
- **`SceneRenderer::draw(device, queue, encoder, target_view, format, size_px, scale, &RenderSnapshot, opts{overlays, background})`.**
  It runs one instanced SDF pipeline per target format, glyph quads from the own atlas in the same painter-ordered instance stream, and an overlay pass
  last (selection, hover and handles at 1 device px).
  - Instance fields: kind, rect, radii, fill (solid, or a gradient index into a storage/uniform buffer), stroke,
    opacity, shadow, clip index.
  - Pipelines and buffers persist across frames. Rebuild them when the format changes.
  - Upload instance data when `snapshot.rev` changes. A camera-only change updates one uniform.
- **`CanvasRenderer: nsh_gpu::GpuRenderer`.** It takes `Arc<Session>` and the core's `FontRegistry` (font bytes by blob id, for swash). On `prepare` it builds the
  pipelines and registers the waker. Each `render` loads the snapshot and calls `SceneRenderer::draw` on
  `frame.target()` inside `catch_unwind`. `animating() = false`.
- **`Offscreen`.** It lazily creates its own device, then
  `render_png(snapshot, Region::Viewport | Region::Node{id, padding} | Region::Rect{..}, scale, background) -> PngImage{bytes, width, height}`.
  It drives the real `CanvasRenderer` path through `GpuContext::new` + `GpuFrame::new`. The pixel area is capped at
  4096², with a structured error above that.
- **Tests (`cargo test -p kyanbasu-render`).** Render the real `CanvasRenderer` offscreen into Rgba8Unorm and
  Bgra8Unorm at scale 1, 2 and 1.6. Probe:
  - interior colour (exact premultiplied sRGB)
  - AA edge coverage (0 < a < 255)
  - corner transparency
  - gradient endpoints and monotonic interpolation
  - stroke align
  - frame clip
  - shadow offset and monotonic falloff
  - text ink inside core layout bounds

  If no adapter is available, print "SKIP: no GPU adapter" and return. This Mac must actually run them.

### 3.4 Native glue (`ext/kyanbasu-native`)
- **Process-wide session.** `static SESSION: OnceLock<Arc<Session>>`; the session owns the `TextService` and shares its `FontRegistry` with the renderer.
- **`#[native_module("kyanbasu-native")]`:**
  1. Check for `--mcp` / `--cli` first.
  2. Register `Canvas` and the `Kyanbasu` module.
  3. Start the agent server once.
- **`Kyanbasu` `#[module]`.**
  - Writes: `dispatch(commands: JsonValue) -> Result<JsonValue, String>` (sync, mutates the Session only). The
    planned `input(event)` fallback was not needed: the Rust `Canvas` path works (§2.4).
  - Reads and helpers: `node(id)`, `scrubbing()` (true while an inspector scrub gesture is open) and
    `pickOpenPath()` (native open panel).
  - Signal accessors via `cx`: `layers(cx)`, `selection(cx)`, `inspector(cx)`, `history(cx)`, `toolCamera(cx)`,
    `docMeta(cx)`, each a separate `global::<T>()` signal.
  - `start(cx)` creates a fresh subscription and a `spawn` drain task each call, so hot reload is safe.
- **Shortcuts.** Canvas-focused keys go through the Rust tool machine: V/F/R/O/T/H tools, Delete/Backspace,
  arrows (1 pt, or 10 pt with Shift), Escape, and Space-hold pan. App-wide Cmd+Z, Shift+Cmd+Z, Cmd+S, Cmd+O and
  Cmd+Shift+S come from `nsh/desktop` menus or keymap in TSX, and each calls `Kyanbasu.dispatch`. Verify the API names
  against `.nsh/types` before use.

### 3.5 Agent (`kyanbasu-agent`)

**MCP tools** (15 tools with schemars input and output schemas)

| Tool | Purpose |
|---|---|
| `begin_work`, `end_work` | acquire and release control for this connection |
| `get_document{depth?}` | the document tree |
| `query_nodes{ids?, kind?, name_contains?, text_contains?, parent?, intersects?, limit?}` | node search |
| `get_node{id}` | one node in full |
| `dispatch{commands, expected_rev?, label?}` | apply a batch and return `DispatchOk` or a typed error |
| `undo`, `redo` | history |
| `get_editor_state` | editor state including control |
| `get_changes{since_seq}` | the change log (ring of 4096; `resync_required` on overflow) |
| `hit_test{x, y, space}` | the same hit test the mouse uses |
| `simulate_input{events}` | drives the same tool machine as the mouse |
| `export_png{region, scale, background?, path?}` | returns image content plus `{width, height, rev}` |
| `save{path?}`, `open{path}` | file operations |

Every handler calls `Session` APIs. None of them has its own mutation logic.

**External connections.** Each socket, including a one-shot CLI invocation, gets a distinct
`Agent{client: "mcp-N"}` origin. `begin_work` takes the name from MCP client info. Call it before
writing and call `end_work` when done. `Connection::drop` calls `forget` to release ownership and
remove the connection's Stop marker. The CLI retries once after `begin_work` on `not_in_control`.

**Panel connections.** Each ACP session has a private listener on the same runtime, with a shared
exporter. All its bridges use one `acp-N` identity. Only the panel controls turn boundaries. Dropping
the listener aborts connections and calls `forget`. Panel tools reject file and document lifecycle
actions with `user_only`. The bridge uses `KYANBASU_NO_LAUNCH=1` to avoid relaunching the app.
The panel uses ACP v2 with `../acp-universe` at `82e8dc5`. A prompt reply confirms insertion.
The worker waits for foreground activity followed by an idle state with a stop reason, so
session setup and repeated idle snapshots cannot finish a turn.

The Rust acp-universe SDK launches Claude with strict MCP configuration and Codex with a dedicated
app-server. For Codex it disables inherited servers, apps and plugins. The SDK requires the thread
to confirm on-request approval, user review and a read-only sandbox before checking its MCP
inventory. Only `kyanbasu_panel` can be enabled. This keeps foreign MCP
tools that bypass CLI approval out of the session. External MCP connections are unaffected.
Stop revokes control synchronously, then sends ACP cancellation. Any terminal idle state update within
10 seconds preserves the conversation, including a normal turn end racing Stop. A timeout or protocol
failure tears down the listener and agent connection before another turn can start.

After `stopped_by_user`, wait for the user's instruction before calling `begin_work` again. If
`begin_work` is the first attempt after Stop, it delivers that error once. If a write already
delivered the error, the next acquisition can proceed immediately when the user is idle.

**Tool results.** Only successes carry `structuredContent`, validated against the advertised `outputSchema`.
On failure, `isError: true` accompanies one text block containing the [JSON error envelope](agent-api.md#errors).
For rejected commands the envelope preserves the full `DispatchError`, including the command index and any
gesture label. The CLI prints the envelope to stderr and exits with status 1.

## 4. Testing summary
1. **Core unit and property tests (no GPU, no nsh):**
   - serde round-trip of every public Command
   - batch atomicity (failing command k ⇒ the document is byte-identical)
   - the undo/redo law (proptest over random sequences)
   - gesture coalescing and cancel
   - exclusive control, Busy rejection, Stop rollback, lost pointer-up recovery and no-op publication checks
   - id rules
   - hit-test (z-order, clip, locked, hidden, handles)
   - tool machine driven by synthetic `InputEvent`s (create rect, move, resize with Shift)
   - anchored zoom
   - file round-trip
   - text bounds
   - changes ring overflow
2. **Offscreen wgpu render-to-texture tests** (§3.3).
3. **`nsh test` App.test.tsx:**
   - press tools
   - dispatch through `Kyanbasu.dispatch`
   - layers rows appear
   - select a row and see the inspector values
   - edit an inspector field, and the node changes
   - undo
   - press every Select or menu the shell adds
4. **Agent E2E (`cargo test -p kyanbasu-agent`).** An in-process Session plus the server on a temp `KYANBASU_AGENT_SOCKET`,
   connected with an rmcp client over `UnixStream`:
   1. `tools/list`, `begin_work`, `end_work`, Stop notification and disconnect recovery
   2. `dispatch` a card (frame, gradient rounded rect with shadow, ellipse, text with Japanese characters)
   3. `query_nodes` / `get_node` bounds
   4. a failing batch leaves `rev` unchanged
   5. `undo` / `redo`
   6. `simulate_input` drag-moves a node
   7. `get_changes` order
   8. `export_png`: decode the PNG and probe pixels
   9. the stdio bridge function piped through a duplex

   A separate smoke test runs the bundled binary with `--mcp` after `apple-ship deploy`.

## 5. Risks (top)
| Risk | Mitigation |
|---|---|
| Rust `#[component]` gpu_view input in the mixed host is unverified at runtime | Pre-decided TSX fallback (§2.4). Log every event type in the canvas node. |
| Path dependencies under the nsh host build | Verified by the scaffold gate (§3.1). Repeat the four checks after dependency changes. |
| parley `FontContext`/`LayoutContext` Send-ness | Verified 2026-12-19 (§2.2). Keep the compile-time asserts in core. |
| parley 0.14 needs Rust 1.96 or newer (this machine: 1.100.1) | Never pin a lower toolchain. If something forces a lower one, stop and ask the user. |
| The own glyph atlas is new code (packing, eviction, size buckets, subpixel bins) | Its own `text` implement node with offscreen ink tests (§4). |
| wgpu drift: wgpu 31 is out | Use only `nsh_gpu::wgpu`. No text crate depends on wgpu. Never bump. |
| Signing identities may be missing for apple-ship | Report the exact error. No ad-hoc signing scripts. |
| Renderer panic | `catch_unwind` (§1). |

## 6. Open decisions for the user (not blocking M0)
- Bundled font choice and licence (default: an OFL font if one is available offline, else system fonts).
- Whether to add the Streamable HTTP transport later.
- When to lift rotation and the inline text overlay out of the non-goals.

## 7. As built: verification, deviations, open findings

**Verified (M0 verify node, 2026-12-19).** `nsh check`; `nsh test` 7/7; `cargo test --workspace` (core engine 10 and input
8, render 9 including offscreen Metal pixel tests, agent unit 1 and e2e 1); native `cargo test` 3/3. A live
`apple-ship dev` session showed toolbar, layers, inspector and the GPU canvas; a canvas drag created a rectangle that
undo removed; an agent-built frame (gradient, shadow, ellipse, Latin and Japanese text) appeared live and exported
to PNG (472×312 at scale 2 with 8 pt padding). `apple-ship deploy` and `ship` (signing, notarization) were not run in
that pass, and the `--mcp` bridge was exercised only through the duplex test in the agent e2e.

**Verified after the B1/B2/N1/N2/N10 fixes (2026-12-19).** `cargo test --workspace` passes (core engine 14, input 13,
render 9, agent unit 1 and e2e 1); native `cargo test` 3/3; `nsh check`; `nsh test` 8/8. A live `apple-ship dev`
session confirmed lost pointer-up recovery, hover log behaviour and preservation of an agent fill
across a later inspector stroke edit. The exclusive control changes came after this live verification.

**Pins as built.** `nsh.json` `>=0.10, <0.11`; `nsh-core`/`nsh-gpu` 0.10.1; one `wgpu 30.0.2` in each Cargo lockfile; rmcp
`=3.16.0` (features `server`, `client`, `transport-io`, `transport-async-rw`, `macros`, `schemars`); parley 0.14.0;
swash 0.2.11; etagere 0.3. `nsh-dev` is pinned `=0.10.1` in `ext/kyanbasu-native/Cargo.toml` to keep the generated host graph aligned with the CLI. Font: `assets/fonts/Inter-Regular.ttf` (OFL; licence file alongside).

**Behaviour to know.**
- The demo frame "Dusk" is built through `Session::with_initial_commands` at startup, so a launch is clean and the
  initial demo is not undoable.
- `expected_rev` is checked for every batch, including editor-only ones.
- Shape stream batches stay on atlas page zero and do not inherit a preceding glyph page.
- `create_node` without `parent` makes a root node of any kind. The rectangle tool on the canvas only creates a node
  inside a frame under the pointer; a drag on empty canvas creates nothing. Whether that is intended is not recorded.

**[M0 review](reviews/m0-review.md)** (original verdict `changes_requested`).

**Fixed in `4d3da28`**

- **B2** The current recovery rules are in §2.1.
- **N1** A fresh press cancels the same origin's unfinished drag before hit-testing.
- **N10** No-op batches skip publication. Hover changes reach local readers without evicting agent log entries.

**Fixed in `819effa`**

- **B1** Tool errors carry typed JSON in a single text block and omit `structuredContent`. The agent e2e
  validates successes against the advertised schemas and checks the error envelope. Two TypeScript
  SDK 1.30.0 clients using the deployed `Kyanbasu --mcp` bridge recovered the Busy gesture label and
  validation field path. The CLI returned exit status 1 with JSON on stderr for validation and export failures.

**Fixed in `4141fd0`**

- **N2** The inspector sends one [`edit_paint`](agent-api.md#document-undoable) operation per selected node in
  one batch. Rust applies it to the current draft inside `Session::dispatch`. A stale projection can no longer
  supply the other fills, gradient stops, stroke or shadow fields. A missing edit target fails the batch and
  the inspector displays the dispatch error. Fill indices refer to the order at dispatch time.
- Field edits allow unrelated agent changes without rejecting the UI batch. They also avoid a new node
  version counter and retry path. The existing `Node.rev` travels with saved nodes and undo snapshots.
  Opacity scrubs still use scalar `update_node` commands inside a single gesture.

**Open review findings**

Fixed in M1a

- **N5** The demo is dispatched through the normal `Session` path, then the initial document is marked saved and the
  undo and redo stacks are cleared. A launch is clean and Cmd+Z does not delete the demo.
- **N6** The `dispatch_labeled` documentation now states that `expected_rev` is checked for every batch, including
  editor-only changes.
- **N9** Shape batches use page zero independently of glyph atlas pages, so glyph page changes cannot split or rebind
  shape-only runs.
- **Coverage gap** The undo property tests now cover move/reparent, duplicate and gesture cancel. Live format-change
  and atlas-trim coverage remain open.
- **N3** Agent selection changes cannot interrupt a user opacity scrub. The control gate rejects an
  agent dispatch without control, and the opacity gesture remains owned by the user.
- **N4** Pinch and Cmd/Ctrl-wheel zoom publish transient zoom activity. The renderer reuses the
  nearest glyph bucket during that activity and settles with a fresh raster after it ends.
- **N7** Open and Save perform file I/O outside the editor mutex, then recheck control and document
  identity before publishing the transaction.
- **N8** PointerDown filters locked nodes from a multi-selection. Unlocked selected nodes remain
  movable and locked nodes no longer reject the whole press.

Remaining M0 render test gaps: live target format change and glyph atlas trim lack dedicated unit tests.

## 8. M1a as built (`2e27a83`)

**Verification status.** M1a implementation and three rounds of adversarial headless QA passed at `2e27a83` (with `../acp-universe` at `06f8428`) on `nsh 0.10.1` and `rustc 1.100.1`:
- `cargo test --workspace`: 86 passed (core engine 35, core input 28, render 16 including offscreen Metal pixel tests at `Rgba8Unorm`/`Bgra8Unorm` and 1×/1.6×/2× scales, agent unit 2, agent e2e 1, acp 3 + `client` integration binary), 1 ignored (`snapshot::rebuild_10k` release timing probe).
- `cargo test --manifest-path ext/kyanbasu-native/Cargo.toml`: 3 passed.
- `nsh check`: clean.
- `nsh test`: 12/12 passed (9 `App.test.tsx` tests including `MenuProbe` read-only assertions + 3 bridge tests).
- Lockfiles: upgraded to `nsh 0.10.1` (`nsh-core`, `nsh-gpu`, and `cfg(any())` `nsh-dev =0.10.1`) in `ffda8f5`. Both `Cargo.lock` and `ext/kyanbasu-native/Cargo.lock` are byte-identical from `ffda8f5` through `2e27a83` with a single `wgpu 30.0.2` and zero new external crates.
- Live desktop GUI verification (`apple-ship dev` / `cua-driver`) was blocked during M1a by the locked macOS host display ([reviews/m1a-smoke.md](reviews/m1a-smoke.md)) and executed in the post-M1d live session (§12; [reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md), [reviews/m1-live-verify-ab.md](reviews/m1-live-verify-ab.md)).

**Transform model (`crates/kyanbasu-core/src/geometry.rs`).**
- Core defines an own 6-element `Affine { a, b, c, d, e, f }` mapping `(u, v) -> (a*u + c*v + e, b*u + d*v + f)` (matching kurbo's `[f64; 6]` coefficient order for M1b).
- `NodeInit` and `NodePatch` add `rotation: f64` in clockwise degrees (y-down) around the node's unrotated box centre, normalized on write and import to `(-180, 180]` with `-0.0` stored as `0.0`. Non-finite angles fail with `Validation { path: "rotation" }`.
- `x, y, width, height` remain the unrotated box relative to the parent's unrotated origin. `local(n) = T(x + w/2, y + h/2) * R(theta) * T(-w/2, -h/2)` and `world(n) = world(parent) * local(n)` stay rigid (`SE(2)`), preserving SDF distances, corner radii, stroke widths and font sizes.
- `move_nodes { preserve_world: true }`, `rotate_nodes { ids, by, pivot? }`, `group_nodes` and `ungroup_nodes` invert the destination parent's world transform so world corners stay invariant across rotated containers.
- Selection boxes (`Overlay.selection`) are oriented when all top-level selected nodes share a world rotation and fall back to the union world AABB otherwise. Four quarter-annulus corner zones (4–16 view px outside the selection corners) report `Handle::Rotate` (`Cursor::Grab` / `Grabbing`); `Shift` snaps a single node's local rotation or a multi-selection delta to 15°.
- Single-node rotated resize projects pointer motion onto local axes and keeps the opposite handle (or centre with `Alt`) fixed. Multi-node resize (and group resize, which scales leaf descendants) is exact for uniform scaling and 90°-multiple relative angles, and uses the skew-free approximation `w' = w * hypot(sx * cos phi, sy * sin phi)`, `h' = h * hypot(sx * sin phi, sy * cos phi)` otherwise.

**Schema v2 and migration (`crates/kyanbasu-core/src/file.rs`).**
- `CURRENT_VERSION` is `2`. Schema v2 adds `rotation` (default `0.0`) and `NodeKind::Group { children }`.
- `Document::open` parses raw `serde_json::Value`, rejects version `0` or versions above `CURRENT_VERSION` with `Validation { path: "version" }`, runs the `migrate` chain (`v1_to_v2`), and deserializes with `deny_unknown_fields`.
- `Document::save` writes `version: 2` via temp sibling + `sync_all` + atomic rename.
- `crates/kyanbasu-core/tests/fixtures/m0-v1.kyan` (captured before any v2 schema change) opens node-by-node through `v1_to_v2`.

**Normalize passes 0 and 2 (`crates/kyanbasu-core/src/document.rs`).**
- `Document::normalize` runs inside the writer transaction at the end of every non-gesture batch and at `CommitGesture` before history diffing (never mid-gesture), so undo entries capture normalized node snapshots automatically. It also runs once during `open` before recording the saved token so host font differences do not mark opened files dirty.
- **Pass 0 (auto-sized text):** measures `Text` nodes through `Measure` (`TextService`) and writes laid-out `(width, height)` into `AutoWidth` nodes and `height` into `AutoHeight` nodes (clamped to `>= 0.01`). `Scene::build` retains its laid-out size fallback while a gesture is open.
- **Pass 2 (group fit and empty-group retirement):** visits groups bottom-up by depth. Empty groups are removed from their parent and added to `retired` in the same transaction. Non-empty groups fit to the local AABB `U` of their direct children's oriented corners, shifting children by `-U.min` and relocating the group's parent-space centre so world positions do not move.

**Analytic clip chain and rotated rendering (`crates/kyanbasu-core/src/snapshot.rs`, `crates/kyanbasu-render/src/{stream.rs,scene.rs,scene.wgsl}`).**
- Each `Frame` with `clip_content: true` appends a `Clip { inv, size, radii, parent }` entry (radii clamped to `min(w, h) / 2`) uploaded to storage buffer binding 4 (`clips`). `DisplayItem` carries `clip: Option<u32>` (1-based index) plus `clip_aabb: Option<Rect>` for scissor culling.
- CPU hit-testing (`clip_contains`) walks the full clip chain; the WGSL fragment shader (`clipCoverage`) multiplies analytic rounded-box SDF coverage across up to 8 ancestor clips (deeper chains fall back to the `clip_aabb` scissor for remaining levels).
- Shapes, analytic drop shadows, glyphs and overlays carry `xform: [f32; 6]`. Translation-only text passes its world origin into `GlyphFrame::run` so the 4 horizontal atlas subpixel bins reflect world x and snaps glyph quad origins to device pixels in the vertex shader; rotated text passes `[0, 0]` (binning by node-local `glyph.x` without pixel-origin snapping) and samples the linear atlas mask under the node's affine transform. Translation-only selection outlines and handles also snap to device pixels.
- `Region::Node` PNG export crops to the rotated node's world AABB.

**Groups and arrange (`crates/kyanbasu-core/src/{model.rs,document.rs,snapshot.rs}`, `src/panels/{Inspector,Layers}.tsx`, `src/store/{editor,menu}.ts`).**
- `NodeKind::Group` shares the container interface (`children()`, `children_mut()`, `accepts_child()`) with `Frame` across reparenting, duplication, layer expansion, scene traversal and `.kyan` serialization, while `frame_at`, `clip_content` and `corner_radius` remain frame-only.
- Groups emit no render instances; children inherit group transform, multiplied opacity, visibility and lock. `NodeInit::validate` rejects fills, stroke, shadow and nonzero radii on groups (`Validation { path: "group" }`), and `create_node` rejects `kind: "group"` (`Validation { path: "children" }`).
- World geometry (`Document::world_aabb`, and `Scene::build` resolving group bounds in reverse DFS preorder) derives group bounds from descendants so mid-batch commands never observe stale stored boxes. `world_transform` reads through locked descendants so a locked child moves rigidly with an unlocked ancestor group, while `top_level` and `ancestry` still reject locked targets or locked ancestors.
- Commands: `group_nodes` (inserts at the frontmost member's slot in painter order), `ungroup_nodes` (composes group transform, opacity and visibility into children and retires the group ID), `align_nodes` (`left|center|right|top|middle|bottom` against `selection` or `parent` world AABBs) and `distribute_nodes` (`horizontal|vertical` with equal AABB gaps or explicit `spacing`).
- Group hit promotion (`Scene::promote`): pointer hits and `hit_test` (when `deep` is false) promote to the outermost unentered group ancestor. `entered` is seeded only from **strict ancestors** of the current selection (`2e27a83`), so clicking and dragging an already-selected group moves it as a unit. Double-click enters one level; `Cmd+click` or `hit_test { deep: true }` hits the deepest leaf.
- UI surfaces: Inspector `Rotation °` field and `Arrange` section, the `Arrange` application menu (Group `Cmd+G`, Ungroup `Shift+Cmd+G`, Align ×6, Distribute ×2, Rotate 90° CW/CCW), `Edit -> Select All`, expandable group rows in `Layers`, and canvas-only `Cmd+A`, `Alt+A/H/D/W/V/S` and `Alt+Shift+H/V` shortcuts (`canvas.rs` `capture_keys`). Every new UI control and menu item is disabled when `!canEdit()`.

**Marquee selection (`crates/kyanbasu-core/src/tools.rs`).**
- A Select-tool press on empty canvas, or a drag of `>= 2` view points starting on the body of an unselected root frame that has children, opens a `"Select"` gesture (`Action::Marquee`) and renders the `MARQUEE` overlay (1 px accent outline + 10% fill).
- Candidates exclude hidden and locked nodes; groups participate as units; a root frame matches as a unit only when the marquee contains its entire AABB, otherwise its direct children are tested. Hits use 4-axis SAT between the marquee world AABB and each candidate's oriented box.
- `Shift` adds to the press-time selection; `Escape`, `PointerCancel` or lost pointer-up cancels the gesture and restores the press-time selection; `acquire` returns `busy { gesture_label: "Select" }` while active; committing produces no undo entry. Viewer input while an agent controls keeps click and `Shift`-toggle selection without marquee.

**Visible changes for M0 documents (`docs/m1-architecture.md` §12 U6, accepted).**
1. Rounded frames with `clip_content: true` clip child shapes and glyphs at the rounded corners rather than at the axis-aligned bounding rectangle.
2. Dragging `>= 2` view points on the body of an unselected root frame with children starts a marquee selection instead of moving the frame (a click without a drag still selects the frame, and dragging a selected frame moves it).
3. Drop shadow `(x, y)` offsets live in node-local coordinates and rotate with the node.
4. Opening an M0 v1 file runs normalize pass 0 on auto-sized text (without marking the document dirty), and saving writes schema `version: 2`.

**M0 findings fixed before and during M1a.**
- **N3–N9 and undo proptest coverage:** all seven remaining M0 review items (N3 opacity-scrub control protection, N4 transient zoom glyph reuse, N5 clean initial `"Dusk"` demo state, N6 `expected_rev` doc comment, N7 lock-free file I/O with post-read control/generation check, N8 locked-node filtering on multi-selection drag, N9 shape batching independent of glyph atlas pages) and the undo proptest coverage for move/reparent, duplicate, gesture cancel, rotate, group, ungroup and align are resolved as listed in §7 (`3de74c2`, `fd77369`, `732847a`).
- **Codex strict config origin (`../acp-universe` `fcfe1d0` and `06f8428`, `kyanbasu` `9e57281` and `213d550`):** `acp-codex` dropped the CLI `0.178.0` version pin in strict mode while hardening `check_config` so every disabled direct-tool flag in `config/read` must originate exclusively from the `sessionFlags` layer (rejecting tool overrides from managed or user layers). `kyanbasu-acp` (`213d550`) added test coverage confirming that a mid-session posture violation cancels pending permission requests and closes the session.

## 9. M1b as built (`fe73904`)

**Verification status and lockfile audit (`2e27a83..fe73904`).** M1b implementation and two rounds of adversarial headless QA passed at `fe73904` (`../acp-universe` at `06f8428`, 44/44 workspace tests green) on `nsh 0.10.1` (`b799cb0`) and `rustc 1.100.1`:
- `cargo test --workspace`: 114 `#[test]` cases plus the `kyanbasu-acp` `client` integration binary passed (core lib 1, engine 35, inline 5, input 33, paths 12; render 22 offscreen pixel tests executed on `Apple M4 Max (Metal)` with zero skips; agent unit 2 and e2e 1; acp unit 3), 1 ignored (`snapshot::rebuild_10k` release timing probe).
- `cargo test --manifest-path ext/kyanbasu-native/Cargo.toml`: 3 passed.
- `nsh check`: clean (`No type errors in .`).
- `nsh test`: 18/18 passed (3 native bridge tests, 13 `App.test.tsx`, 2 `tests/ImeProbe.test.tsx`).
- Lockfiles: only stage `m1b-deps-schema-path` (`6c5f184`) touched `Cargo.lock` (`412 -> 419`) or `ext/kyanbasu-native/Cargo.lock` (`387 -> 394`); both remained byte-identical across `6c5f184..fe73904`. Direct pins are `kurbo = "=0.13.2"` and `linesweeper = "=0.5.0"` in `kyanbasu-core`, and `kurbo = "=0.13.2"` and `lyon_tessellation = "=1.0.23"` in `kyanbasu-render`. `lockdiff.py` against `2e27a83` confirms `added=7 removed=0` (`kurbo 0.13.2`, `linesweeper 0.5.0`, `polycool 0.4.0`, `lyon_tessellation 1.0.23`, `lyon_path 1.0.19`, `lyon_geom 1.0.20`, `float_next_after 1.0.0`), zero version moves, a single `wgpu 30.0.2`, and existing-entry `DEPS-CHANGED` confined to `serde` on locked `arrayvec 0.7.9` and `smallvec 1.16.6` ([m1-architecture.md](m1-architecture.md) §12 U3).
- Live desktop GUI and real macOS AppKit IME checks were deferred during the locked-display run and executed in the post-M1d live session (§12; [reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md), [reviews/m1-live-verify-ab.md](reviews/m1-live-verify-ab.md)).

**Schema v3, migration, radial fills and extended strokes (`crates/kyanbasu-core/src/{file.rs,model.rs,paint_edit.rs}`).**
- `CURRENT_VERSION` is `3`. `Document::open` chains `v1_to_v2` and `v2_to_v3` on raw `serde_json::Value` before `deny_unknown_fields` deserialization, rejecting `version == 0` or `> 3` with `Validation { path: "version" }`.
- Both committed fixtures — `tests/fixtures/m0-v1.kyan` (`v1 -> v3`) and `tests/fixtures/m1a-v2.kyan` (`v2 -> v3`, generated at `f83abc2` before v3 changes with rotated frames, groups, strokes, Latin/CJK text and retired tombstones) — migrate cleanly, save as `version: 3`, and reopen identically.
- Schema v3 adds `NodeKind::Path { path: String, fill_rule: NonZero | EvenOdd }`, `Paint::RadialGradient { from, to, stops }` (`FillMode::Radial` in `PaintEdit`, circular distance in node-local points), and `Stroke` fields `dash: Vec<f32>` (`<= 16` finite non-negative entries, empty for solid or sum `>= 0.1`), `dash_offset: f32` (`0.0`), `cap: Butt | Round | Square`, `join: Miter | Round | Bevel`, and `miter_limit: f32` (`> 0.0`, default `4.0`). `NodePatch` adds `fill_rule` and `stroke_patch: Option<StrokePatch>` (mutually exclusive with `stroke`).

**Vector paths, normalize pass 3, hit-testing, flatten and destructive booleans (`crates/kyanbasu-core/src/{path.rs,document.rs,snapshot.rs}`).**
- `path::parse` checks ASCII SVG token characters (preventing trailing-garbage prefix parses), parses with `kurbo::BezPath::from_svg`, and requires finite coordinates plus at least one segment with positive width or height (`Validation { path: "path" }`).
- **Normalize pass 3 (`path::refit`):** executes on `Path` leaves before pass 2 (group fit) in `Document::normalize`. It translates curves so local bounds start at `(0, 0)` with box `width`/`height` clamped to `>= 0.01` (keeping horizontal and vertical segments selectable without altering the flat curve), shifts `(x, y)` through `Affine::rotate_deg(rotation)` so rotated world geometry never drifts, writes canonical absolute SVG (`M/L/Q/C/Z`), and returns `None` when already canonical and fitted so second-pass `normalize` stays `Arc::ptr_eq` idempotent. Patching `width` or `height` on a `Path` scales its `BezPath` non-uniformly in local space.
- **Hit-testing (`path::hit`):** tests visible strokes first against open segments within local radius `stroke.width / 2 + 3 / zoom`, then tests visible fills by closing contours implicitly and matching `BezPath::winding` against `NonZero` or `EvenOdd`.
- **Path and boolean commands:**
  - `edit_path { id, ops }` applies a non-empty sequence of `insert`, `move` (translating attached handles with the anchor), `set_handles` (promoting quadratic segments to exact cubics and rejecting non-existent outer handles on open endpoints), `delete`, and `close` operations addressed by `(subpath, index)`.
  - `flatten_nodes { ids }` converts `Rectangle` (with per-corner radii) and `Ellipse` (8-arc unit-circle transform with exact start/end closure) to `Path` in place, preserving node IDs, z-order, transform, and style (`corner_radius` reset to `[0; 4]`).
  - `boolean_nodes { ids, op: union | subtract | intersect | exclude, id?, name? }` orders `>= 2` top-level `Frame`/`Rectangle`/`Ellipse`/`Path` operands in painter order, maps closed outlines into the frontmost operand's parent space, resolves each operand's own fill rule via self-union before combining with `linesweeper::binary_op` inside `catch_unwind` (converting any solver error, disjoint subtraction, empty result, or panic into `Validation { path: "boolean" }`), inserts one `EvenOdd` path at the frontmost operand's slot (inheriting the bottom operand's style and default name for `subtract`, and the frontmost operand's otherwise), and deletes/retires all operand subtrees. Undo swaps the retired operands back and retires the boolean result ID.

**Pen tool and on-canvas point editing (`crates/kyanbasu-core/src/{tools.rs,tools/pen.rs,history.rs,session.rs}`, `src/panels/{Toolbar,Inspector}.tsx`, `src/store/menu.ts`).**
- `Tool::Pen` (`P`, Toolbar Pen button) stores its draft in `InputState.pen` and never opens a long-lived gesture, so external or panel `acquire` succeeds mid-draft and clears transient input.
- Clicking places a corner; dragging `>= 2` view px pulls symmetric cubic handles (`Alt` breaks symmetry to outgoing-only); clicking within `6` view px of the first anchor closes the contour and returns to `Tool::Select`; `Enter`/`Return` or `Escape` finishes and returns to `Tool::Select`.
- Each `PointerUp` commits an `"Add point"` undo entry storing `[before, after]` `Pen` snapshots (`Entry.pen`). Because a one-point SVG contour is degenerate, the first anchor records an editor-only `Entry::draft_only()` step (undo/redo steps back to anchor 1 while in `Tool::Pen`, and is a document no-op if traversed outside `Tool::Pen`). The second anchor allocates a fresh UUID (avoiding retired-ID collisions when branching after undo) and dispatches `CreateNode` with an unfilled, default-stroked `Path`; later anchors dispatch `EditPath`.
- Double-clicking a selected unlocked `Path` in `Tool::Select` enters `PointEdit`. Pressing an anchor or handle knob within `5` view px starts a single `"Edit path"` gesture (`Escape` cancels and rolls back; commit runs pass 3 refit). `Delete`/`Backspace` deletes the selected anchor if the remaining curve is non-degenerate; clicking outside exits `PointEdit`.
- `Overlay` adds `anchors`, `active_anchor`, `knobs`, and flattened cubic preview `stems` (`STEM` instance kind), all excluded when `DrawOptions.overlays` is false.
- UI controls — Toolbar `Pen`, Inspector `Path` (`Union`, `Subtract`, `Intersect`, `Exclude`, `Flatten`, `Fill rule`), `Fill` `Radial` mode, `Stroke` (`Dash pattern`, `Dash offset`, `Miter limit`, `Butt`/`Round cap`/`Square`, `Miter`/`Round join`/`Bevel`), and `Arrange` menu path items — all gate on `canEdit()`.

**Path rendering: `lyon_tessellation` and conditional 4× MSAA (`crates/kyanbasu-render/src/{paths.rs,stream.rs,scene.rs,scene.wgsl}`).**
- `scene.rs` constructs an explicit shared `PipelineLayout` (group 0 scene uniform + 4 storage buffers; group 1 glyph atlas texture + linear sampler) shared across `single` (1× SDF/glyph/overlay), `multi` (4× SDF/glyph), and `path` (4× indexed `Float32x2` mesh via `pathVs`/`pathFs`).
- `Meshes` caches local-space `lyon::FillTessellator` and `StrokeTessellator` vertex/index buffers by `(NodeId, rev)` guarded by `Weak<Node>` pointer identity (preventing cache hits across document replacements or undo branches that reuse `(id, rev)`), retaining only meshes referenced by the current display list on rebuild. Non-empty `Stroke.dash` expands through `kurbo::dash` before stroke tessellation (`miter_limit` clamped to `>= 1.0`).
- `Frame`, `Rectangle`, and `Ellipse` fills and solid strokes stay on the analytic SDF fast path (`Inside`/`Center`/`Outside` stroke alignment). Primitives with dashed strokes draw their fill on the SDF path and emit a centered stroke mesh on the `path` pipeline. (`Path` drop shadows remain skipped in `stream.rs` until M1c's offscreen mask+blur pass.)
- `SceneRenderer::draw` allocates and binds a pooled 4× MSAA color attachment (`StoreOp::Discard`, resolving into `target`) **only** when `has_paths` is true (`batches.iter().any(|b| b.mesh.is_some())`); path-free scenes render directly at 1×, and the final `LoadOp::Load` overlay pass always renders at 1× onto `target`. `pathFs` evaluates the same 8-level analytic `clipCoverage` chain and solid/linear/radial `Brush` stack as SDF shapes, preserving exact painter interleaving.

**Inline text editing and IME state machine (`crates/kyanbasu-core/src/{inline.rs,session.rs,text.rs}`, `ext/kyanbasu-native/src/bridge.rs`, `App.tsx`).**
- `EditorState.text_edit` holds `Option<TextEdit { node, base (skipped in JSON), origin, anchor, caret, composition: Option<Composition { text, cursor }>, created_empty }>` as editor state rather than a long-lived gesture.
- **Gate-set invariant:** `SetTextSelection` and `SetComposition` are the **only** additions to `Command::editor_only()` in M1 (`command::inline_editor_commands_are_controller_only`). Neither is in `view_only()`, so both require controller ownership, never advance `rev`, and push no undo entries. `BeginTextEdit`, `EditText` (half-open Unicode scalar range replacement `[start, end)`, usable standalone or during an edit session), and `EndTextEdit` use the default-deny document gate.
- Committed text mutates the draft live per keystroke; `composition` exists only in `EditorState.text_edit` and `Overlay.text_edit` (`TextGeometry` carrying the node's world `Affine`, Parley `caret`, `selection` rects, `underline` spans, and a temporary `preedit` `TextLayout`) and never enters `Document`, `.kyan` saves, undo entries, or `overlays: false` PNG exports (`SceneRenderer` forces stream rebuilds while `projection.is_some()` so ending composition at the same `rev` restores committed glyphs).
- `EndTextEdit { commit: true }` records one `"Edit text"` `Entry` diffed from `base` (or restores `base` and retires the provisional node ID when `created_empty` finishes empty); `commit: false` (`Escape`) restores `base`. Idle sessions (`composition.is_none()`) auto-commit before other document commands, `Undo`/`Redo`, `Save`, and `acquire` (committing, closing `text_edit`, and transferring control in one publication). While `composition.is_some()`, `acquire` and unrelated document commands fail with `Busy { gesture_label: "Edit text" }`, `Save` writes committed text without closing the session, and Inspector `Content` (`Origin::Ui`) is readonly and rejected with `Busy`. `Stop` (`revoke`) cancels an agent's open `text_edit` back to `base` and returns control to `Controller::User`; voluntary agent release keeps committed characters and drops `composition`.
- **Native IME sink (`App.tsx`, `bridge.rs`):** `<App>` mounts an opacity-0 autofocus `nsh/base` `<Input>` above `<Canvas>` inside `<Each of={canEdit() && inlineInput().id ? [inlineInput().id] : []} key={id => id}>`, positioned at the projected view-space caret (`Kyanbasu.inlineInput`). Keying `<InlineSink>` by node ID remounts and focuses a fresh sink on direct node-to-node edit transitions while keeping late `onBlur` callbacks isolated to the previous node (`fe73904`). `Kyanbasu::text_input` verifies `Controller::User` and matching `edit.node`, ignores host `onSelectionChange` callbacks while `edit.composition.is_some()` so UTF-16 marked-text ranges cannot corrupt committed `anchor`/`caret` (`fe73904`), converts idle UTF-16 selection offsets to Unicode scalar indices, diffs `onChange` values against committed content around `(anchor, caret)` into `EditText`, maps `onCompositionChange` to `SetComposition` (placing `cursor` at `text.chars().count()`), and dispatches as `Origin::Input` guarded by `expected_rev`. Headless `tests/ImeProbe.test.tsx` verifies sink focus, composition/input/blur delivery above `<Canvas>`, and `<Canvas>` `P` key-capture restoration after blur.

## 10. M1c as built (`bc56356`)

**Verification status and lockfile audit (`5b24e3c..bc56356`).** M1c implementation and two rounds of adversarial headless QA passed at `bc56356` (`../acp-universe` at `06f8428`, 44/44 workspace tests green) on `nsh 0.10.1` (`b799cb0`) and `rustc 1.100.1`:
- `cargo test --workspace`: 135 `#[test]` cases plus the `kyanbasu-acp` `client` integration binary passed (core lib 1, engine 36, images 7, inline 5, input 33, paths 12; render 35 including 34 offscreen pixel tests executed on `Apple M4 Max (Metal)` with zero skips; agent unit 2 and e2e 1; acp unit 3), 1 ignored (`snapshot::rebuild_10k` release timing probe).
- `cargo test --manifest-path ext/kyanbasu-native/Cargo.toml`: 3 passed.
- `nsh check`: clean (`No type errors in .`).
- `nsh test`: 21/21 passed (3 native bridge tests, 16 `App.test.tsx`, 2 `tests/ImeProbe.test.tsx`).
- Lockfiles: only stage `m1c-deps-schema-images-core` (`7afe402`) touched `Cargo.lock` (`419 -> 421`) or `ext/kyanbasu-native/Cargo.lock` (`394 -> 396`); both remained byte-identical across `7afe402..bc56356`. `crates/kyanbasu-core/Cargo.toml` pins `zune-jpeg = "=0.5.17"`, `png = "=0.18.1"`, `sha2 = "=0.11.3"`, and `base64 = "=0.23.1"` (no `image` crate). `lockdiff.py` against `5b24e3c` confirms `added=2 removed=0` (`zune-core 0.5.5`, `zune-jpeg 0.5.17`), zero version moves, `DEPS-CHANGED` confined to `kyanbasu-core 0.1.0`, and a single `wgpu 30.0.2`.
- Live desktop GUI checks were deferred during the locked-display run and executed in the post-M1d live session (§12; [reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md), [reviews/m1-live-verify-cd.md](reviews/m1-live-verify-cd.md)).

**Schema v4, fixtures, `ImageStore`, and U1/U2 embedded base64 storage (`crates/kyanbasu-core/src/{file.rs,image.rs,model.rs,history.rs,session.rs}`).**
- `CURRENT_VERSION` is `4`. `Document::open` runs `v1_to_v2 -> v2_to_v3 -> v3_to_v4` on `serde_json::Value` before `deny_unknown_fields` deserialization, rejecting `version == 0` or `> 4` with `Validation { path: "version" }`.
- All three committed fixtures — `tests/fixtures/m0-v1.kyan` (`v1 -> v4`), `tests/fixtures/m1a-v2.kyan` (`v2 -> v4`), and `tests/fixtures/m1b-v3.kyan` (`v3 -> v4`, captured on v3 in `7afe402` before v4 changes with rotated rounded clip frames, groups, an `evenodd` `ring` path with radial gradient and `[5, 3]` square-cap miter stroke, and `retired` tombstones) — migrate cleanly, save as `version: 4`, and reopen identically.
- Schema v4 lifts the `Text` drop-shadow restriction (`shadow` is valid on every non-`Group` kind), adds `layer_blur: Option<Blur { radius, visible }>` and `background_blur: Option<Blur>` (`radius` finite in `0.0..=256.0`; `Group` rejects `background_blur` alongside fills, stroke, shadow, and corner radii with `Validation { path: "group" }`; `NodePatch` clears either blur with explicit `null`), and adds `Paint::Image { image: "sha256:<64 lowercase hex>", scale_mode: Fill | Fit | Crop | Tile, transform: Option<[f64; 6]>, opacity: 0.0..=1.0 }` on `fills` and `stroke.paint`.
- `ImageStore` (`RwLock<HashMap<String, Arc<ImageData>>>`) is owned by `Session` alongside `FontRegistry` and maps `sha256:<hex>` of the original encoded bytes to `ImageData { width, height, rgba, encoded }` (premultiplied row-major RGBA8). `ImageStore::insert` enforces `MAX_IMAGE_BYTES = 32 MiB` (`image.size`) and `1..=8192` per side (`image.dimensions`; oversized JPEG headers and indexed PNGs fail inside decoding as `image.data`), accepts only PNG (`png =0.18.1`, straight-to-premultiplied conversion) and JPEG (`zune-jpeg =0.5.17`, strict RGBA/Luma decode) per [m1-architecture.md](m1-architecture.md) §12 U2 (`image.format` otherwise), and runs inside `catch_unwind` outside both `Session.editor` and `ImageStore` write locks (N7 pattern).
- Every `Session::dispatch` transaction checks `self.images.validate(&draft.version.doc)` (`Validation { path: "image" }` on missing hashes). `Scene::build` pins `Arc<HashMap<String, Arc<ImageData>>>` for all `display_list` references inside `RenderSnapshot.images` so outstanding renders never race with save-time GC.
- Per §12 U1, `FileData` adds `images: BTreeMap<String, String>` (omitted when empty). `Document::save` (`bc56356`) embeds standard base64 of `encoded` **only** for hashes referenced by `self.nodes` (excluding deleted undo-only blobs from `.kyan` files). After a non-viewer `Command::Save` commits, `Session` prunes `ImageStore` (`ImageStore::prune`) to hashes referenced by `draft.version`, `draft.gesture_start`, `draft.state.text_edit` base, `editor.undo`, and `editor.redo` (viewer saves during agent control skip pruning so an agent's in-flight `load_image -> dispatch` cannot be evicted). `Document::open` decodes `data.images`, verifies `sha256:<hex>` digest equality (`Validation { path: "image.hash" }`) and reference completeness (`Validation { path: "image" }`), and merges into `Session.images`. `history::Entry` stays pure `Arc<Node>` pointer swaps.

**`import_image`, panel path guard, and UI entry points (`crates/kyanbasu-core/src/session.rs`, `crates/kyanbasu-agent/src/{lib.rs,client.rs,tools.rs}`, `ext/kyanbasu-native/src/bridge.rs`, `src/store/{editor,menu}.ts`, `src/panels/Inspector.tsx`).**
- `import_image { data?, path?, name?, parent?, x?, y? }` is the 16th MCP tool (`Kyanbasu --cli call import_image`), returning `ImportedImage { image, width, height, node_id }`. `Session::load_image` checks exclusive control first, rejects panel agents (`AgentKind::Acp`) passing `path` with `ErrorKind::UserOnly` **before** any filesystem access (checked at both `kyanbasu-agent/src/tools.rs:321` and `session.rs:414`, even when `data` is also provided), bounds local file reads with `.take(MAX_IMAGE_BYTES + 1)` outside the editor mutex, inserts into `ImageStore`, and dispatches one undoable `CreateNode` (`Rectangle` sized `1 pt/px` at `(x, y)` default `(0, 0)` with a single `Fill` `Paint::Image`).
- To carry 32 MiB base64 images and 4096² PNG exports over newline-delimited JSON-RPC, `AsyncRwTransport::with_max_line_length` is raised to `44 MiB` on server sockets and `96 MiB` on the CLI client. One-shot `--cli call import_image` auto-acquires on `not_in_control` and never retries `stopped_by_user`.
- UI surfaces: `Insert -> Image…` (`menu.ts`, native `Kyanbasu.pickImagePath` filtering `png`/`jpg`/`jpeg` -> `Kyanbasu.importImage` + `set_selection`), Inspector `Fill` (`Image…` / `Replace Image…` via `Kyanbasu.loadImage` preserving `scale_mode` and `opacity`, `Fill`/`Fit`/`Crop`/`Tile` choices, `Image opacity %`), Inspector `Effects` (`Layer Blur` on all kinds and `Background Blur` on non-groups: add/remove, `Visible` checkbox, `0..=256` radius), and `Drop shadow` enabled on `Text` and `Path`. `patchSelection` re-reads `Kyanbasu.node(id)` synchronously before `update_node` so fill and blur edits preserve sibling paints and effects; every menu item and Inspector control disables on `!canEdit()`.

**`visual_bounds` and `Region::Node` export crop (`crates/kyanbasu-core/src/snapshot.rs`, `crates/kyanbasu-render/src/offscreen.rs`).**
- `Scene::build` computes world-space `Geometry.visual_bounds` per node (`RenderSnapshot::visual_bounds(id)`):
  - **Stroke extent (`effect_bounds`):** analytic SDF primitives expand `aabb` by `0` (`Inside`), `width / 2` (`Center`), or `width` (`Outside`). Because `lyon` tessellates `Path` nodes and dashed primitives centered on the outline regardless of `StrokeAlign` (`bc56356`), mesh strokes always expand by `width / 2`, multiplied by `miter_limit.max(1.0)` when `join == Miter`.
  - **Drop shadow extent:** transforms local `(shadow.x, shadow.y)` by the linear part of the node's world `Affine` and expands by `(|offset.x| + 1.5 * blur + spread).max(0)` and `(|offset.y| + 1.5 * blur + spread).max(0)` (`3σ` with `σ = blur / 2`).
  - **Container and `layer_blur` extent:** reverse container traversal sets `Group` `visual_bounds` to the union of visible children's `visual_bounds` (or `aabb` if empty), unions visible children's `visual_bounds` into unclipped `Frame`s (`clip_content == false`) while keeping `clip_content == true` frames bounded to their own `effect_bounds`, and expands by `1.5 * layer_blur.radius` (`3σ`) when `layer_blur` is visible.
- `Offscreen` (`crop` for `Region::Node { id, padding }`) crops to `visual_bounds` padded by `padding`, capturing rotated strokes, miters, shadows, and blur tails without clipping.

**Layer graph, pooled `T_scene`, separable premultiplied blur, isolated opacity (U5), layer & background blur, and text/path/image shadows (`crates/kyanbasu-render/src/{stream.rs,scene.rs}`, `crates/kyanbasu-render/src/scene/{effects.rs,effects.wgsl}`).**
- **Direct path vs `Op` graph:** `Stream::build` emits `ops: Vec<Op>` (`Draw(range)`, `Push { bounds, opacity, radius, clip }`, `Pop { exclude }`, `Backdrop { bounds, radius, mask, opacity }`, `Shadow { bounds, shadow, mask, clip }`) only when a visible item or ancestor needs isolation, blur, backdrop blur, or a rasterized shadow. When `ops.is_empty()`, `SceneRenderer::draw` keeps the direct 1× / 4× MSAA render pass into `target`.
- **Pooled `T_scene` and memory bounds ([m1-architecture.md](m1-architecture.md) §11 R13):** When `!ops.is_empty()`, `Effects::render` allocates a 1× root surface `T_scene` (`RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_SRC | COPY_DST`, required because `GpuFrame::target()` is neither sampleable nor copyable), runs the `Op` stack, and blits `T_scene` to `target` before the final 1× `LoadOp::Load` overlay pass. Intermediate layer `Area`s live in root pixel space with `step = 2^k` chosen so `max(w, h) / step <= 2048` and dimensions bucketed to multiples of 16 px. `Effects.pool` reuses textures with `Arc::strong_count == 1`, trims unused entries after 2 frames (`tick()`, `age <= 2`), enforces a `384 MiB` cap plus an `ErrorFilter::OutOfMemory` scope, and falls back to drawing raw `Op::Draw` batches directly if exhausted. Ranges inside `Effects` allocate a pooled 4× MSAA resolve attachment only when a batch carries a path mesh.
- **Separable premultiplied Gaussian blur and spread (`effects.rs:352-389`, `effects.wgsl:47-71, 81`):** Converts blur radius to `σ_px = 0.5 * radius * density` (`σ = radius / 2`). While `σ_px / step > 16` (or `|spread_px| / step > 64`), `blur` box-downsamples by `2×` per pass (`div_ceil(2)`), propagating `clamp` (`p.src.w`) so odd-sized backdrop downsamples clamp to edge texels rather than discarding or bleeding transparent borders (`bc56356`). Separable horizontal and vertical passes then evaluate morphological alpha `spread` (`±|spread|` dilation/erosion) and normalized `3σ`-radius 1D Gaussian weights, clamping output to `min(color.rgb, vec3(color.a))` to preserve premultiplied `rgb <= a`.
- **Isolated opacity (§12 U5) and `layer_blur`:** `Stream::build` opens an `Op::Push` layer for any node with `layer_blur.radius > 0`, any `Group` or `Frame` with `opacity < 1.0` (compositing children at `opacity = 1.0` inside the layer before a single attenuated `Pop` blit), and any leaf with `opacity < 1.0` binding `> 1` `Paint::Image` across fills/stroke. `Op::Pop` blurs by `radius` and composites with `opacity` and ancestor analytic `clipped()` SDF coverage up to the parent layer's `stop` clip.
- **Masked `background_blur` and frosted-glass shadow exclusion (`bc56356`):** `Op::Backdrop` executes in the parent surface *before* the node's own isolated layer opens. It copies (`copy_texture_to_texture` at `ratio == 1`, or clamped filter blit when downsampled) the parent region `item.aabb` padded by `⌈1.5 * radius * density⌉`, blurs with edge clamping (`clamp = true`), renders the node's alpha mask (`camera.pad.x = 1`: SDF shape coverage, `lyon` path fill mesh respecting `evenodd` holes, or glyph alpha) at native parent resolution in `<= 2048×2048` tiles, and composites `mix(original, blurred, mask.a * node.opacity)` under a tile scissor. When the same node also casts an analytic or rasterized drop shadow (`bc56356`), the shadow renders into an `exclude`-masked wrapper layer whose `Op::Pop { exclude: Some(mask) }` multiplies by `1.0 - mask.a` (`effects.wgsl:73`), keeping the shadow strictly exterior to the frosted glass.
- **Text, path, and image drop shadows:** Non-image `Frame`, `Rectangle`, and `Ellipse` nodes without `layer_blur` keep the single-pass analytic SDF `SHADOW` fast path. `Text`, `Path`, and `Paint::Image`-filled nodes emit `Op::Shadow`, rotating `(shadow.x, shadow.y)` by the linear part of `item.transform`, rasterizing node alpha into a `visual_bounds` surface, running separable `spread` + Gaussian `blur`, tinting by premultiplied `shadow.color * alpha`, and compositing behind the node with ancestor clip coverage.

**GPU image paint cache and sampling (`crates/kyanbasu-render/src/{stream.rs,scene.wgsl}`, `crates/kyanbasu-render/src/scene/{images.rs,mip.wgsl}`).**
- `Images` caches `Rgba8Unorm` GPU mip-chain textures keyed by `sha256:<hex>` under a `256 MiB` LRU budget (`BUDGET = 256 << 20`, evicting oldest `used` entries after binding the current frame's draws).
- On cache miss, `upload_image` CPU box-filters premultiplied pixels by `2×` steps until `max(width, height) <= min(device.max_texture_dimension_2d, 4096)`, uploads mip 0 via `queue.write_texture`, and generates all `⌊log2(max(w, h))⌋ + 1` mip levels on GPU via `mip.wgsl` linear blit passes.
- Image batches reuse bind group slot 1 (`ClampToEdge` trilinear sampler for `Fill`/`Fit`/`Crop`, `Repeat` trilinear sampler for `Tile`), inserting batch barriers around image draws and splitting multi-image paint stacks across consecutive draws. `scene.wgsl` (`paint`, modes `2..=5`) evaluates aspect-preserving `Fill` (`max` scale) and `Fit` (`min` scale), affine-transformed `Crop` (`matrix * (p / size) + offset`), and zoom-scaled `Tile` (`extent = natural * camera.zoom`) via `textureSampleGrad` multiplied by premultiplied paint `opacity`, shared across SDF shapes, strokes, and `4×` MSAA paths.

## 11. M1d as built (`b0f80a5`)

**Verification status and lockfile audit (`4f1463f..b0f80a5`).** M1d implementation and three rounds of adversarial headless QA passed at `b0f80a5` (`../acp-universe` at `06f8428`, 44/44 workspace tests green) on default `nsh 0.10.1` (`b799cb0`) and `rustc 1.100.1`:
- `cargo test --workspace`: 165 `#[test]` cases plus the `kyanbasu-acp` `client` integration binary passed (core lib 13, engine 44, images 7, inline 6, input 41, paths 12; render 36 including 35 offscreen pixel tests executed on `Apple M4 Max (Metal)` with zero skips; agent unit 2 and e2e 1; acp unit 3), 2 ignored release timing probes (`snapshot::rebuild_10k`, `snapshot::components_10k`).
- `cargo test --manifest-path ext/kyanbasu-native/Cargo.toml`: 3 passed.
- `nsh check`: clean (`No type errors in .`).
- `nsh test`: 25/25 TSX tests (`App.test.tsx` 23, `tests/ImeProbe.test.tsx` 2) plus 3 native bridge tests passed.
- Lockfiles: M1d adds **zero** new crates ([m1-architecture.md](m1-architecture.md) §4.11; own layout engine in `kyanbasu-core`, zero `taffy` dependency on `kyanbasu-*`). Both `Cargo.lock` (`421` packages, SHA-256 `5ea986ff...`) and `ext/kyanbasu-native/Cargo.lock` (`396` packages, SHA-256 `95678b76...`) remained byte-identical to `7afe402` across all six M1d commits (`280c23b..b0f80a5`) with a single `wgpu 30.0.2` and zero `Cargo.toml` edits.
- Live desktop GUI checks were deferred during the locked-display run and executed in the post-M1 live verification and fix session (§12; [reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md), [reviews/m1-live-verify-cd.md](reviews/m1-live-verify-cd.md)).

**Schema v5 and v1–v4 migration chain (`crates/kyanbasu-core/src/{file.rs,model.rs}`, `crates/kyanbasu-core/src/layout/tests.rs`).**
- `CURRENT_VERSION` is `5`. `Document::open` runs `v1_to_v2 -> v2_to_v3 -> v3_to_v4 -> v4_to_v5` on `serde_json::Value` before `deny_unknown_fields` deserialization, rejecting `version == 0` or `> 5` with `Validation { path: "version" }`.
- All four committed fixtures — `tests/fixtures/m0-v1.kyan` (`v1 -> v5`), `tests/fixtures/m1a-v2.kyan` (`v2 -> v5`), `tests/fixtures/m1b-v3.kyan` (`v3 -> v5`), and `tests/fixtures/m1c-v4.kyan` (`v4 -> v5`, generated on v4 before v5 changes in `280c23b` with 2 embedded base64 PNG/JPEG images, four image scale modes, `layer_blur`, `background_blur`, text and path shadows, isolated `Group`/`Frame` opacity `< 1`, `evenodd` dashed `ring` path, rotated rounded clip, and `retired` tombstones) — migrate cleanly, save as `version: 5` (preserving embedded image blobs), and reopen identically with `Arc::ptr_eq` idempotence (`layout::tests::migrations`).
- Schema v5 adds `layout: Option<AutoLayout>` (`direction: horizontal | vertical`, `gap`, `padding: [t, r, b, l]`, `primary_align: start | center | end | space_between`, `counter_align: start | center | end`, `wrap`, `counter_gap`) and `component: Option<ComponentDef { description }>` on `NodeKind::Frame`; adds `NodeKind::Instance { component, children, clip_content, layout, overrides }`, `Kind::Instance`, and `OverrideField` (33 snake_case field keys); and adds `source`, `layout_sizing { horizontal, vertical: fixed | hug | fill }`, `layout_positioning: auto | absolute`, and `min_width` / `max_width` / `min_height` / `max_height` on `NodeInit` (omitted when default on save). `NodePatch` adds nullable `layout` and `min_*`/`max_*` bounds, `layout_sizing`, `layout_positioning`, and main-only `component_description`.

**Auto Layout engine — normalize pass 1 (`crates/kyanbasu-core/src/{layout.rs,document.rs,path.rs,snapshot.rs}`).**
- Inside `Document::settle`, pass 3 (`path::refit`) and pass 0 (`layout::measure_leaves`, measuring auto-sized and constrained `Text` nodes through `Measure` and clamping leaf bounds) run first, followed by a bounded loop (`0..=MAX_DEPTH`) alternating pass 1 (`layout::run`) and pass 2 (`fit_groups`, which preserves allocated `Fill` axes on groups in flow via `layout::intrinsic_size`).
- `layout::run` sorts layout containers (`Frame` and `Instance` with `layout.is_some()`) by depth and executes up to `max_depth + 3` waves of bottom-up measure (`arrange = false`, writing `Hug` container sizes) and top-down arrange (`arrange = true`, distributing `Fill` space via iterative min/max saturation freezing in `distribute`, breaking `wrap` lines against minimum `bound(n, a, 0.)` fill basis and `counter_gap`, re-measuring wrapped `Fill` or capped `Text` nodes via `Measure`, and writing settled local `x`/`y` and `width`/`height` into nodes per D18).
- Hidden (`!visible`) and `Absolute` children skip flow. Rotated children participate by their parent-local AABB (`extent`: `w * |cos θ| + h * |sin θ|`) with centre-pivot offset compensation `(extent - size) / 2`. A `Hug` parent measures a `Fill` child at its stored/intrinsic size (`fills` requires `parent != Hug`). Zero-extent 1D `Path` lines (`bounds.width() == 0` or `height() == 0`) preserve their allocated box on the zero axis without scaling or refit drift (`0c3b5f7`), and `Scene::build` shares `layout::text_axes` and `layout::bound` (`0c3b5f7`) so constrained/fill text scene boxes match settled layout geometry.
- Explicit `x` or `y` updates on an `Auto` child inside a layout container fail with `Validation { path: "x" | "y" }` (`"managed by auto layout"`, unless `layout_positioning: "absolute"` is set in the same patch). Explicit `width` or `height` updates switch that axis from `Hug`/`Fill` to `Fixed` (adjusting `TextSizing` to match).

**Canvas flow reorder, insertion bar overlay, drag-out, and Auto Layout UI (`crates/kyanbasu-core/src/{tools.rs,snapshot.rs}`, `crates/kyanbasu-render/src/stream.rs`, `src/panels/Inspector.tsx`).**
- Dragging a single unlocked top-level `Auto` child inside a layout container (`source.is_none()`) computes the target slot via `insertion()` (matching nearest cross-axis wrapped line before primary-axis distance, skipping hidden/absolute siblings in geometry while indexing the full child list after detach) and publishes world-space `Overlay.insertion_bar: Option<(Point, Point)>` without mutating document nodes mid-gesture. `stream.rs` draws `insertion_bar` as an antialiased accent `STEM` line in the 1× overlay pass (offscreen Metal pixel test `insertion_bar_follows_rotated_flow_and_stays_thin` at 0° and 30°).
- Releasing inside the frame dispatches `MoveNodes` + `CommitGesture`, settling pass 1 into one `"Move"` undo entry; `Escape` or control takeover discards the preview. Releasing outside the frame's local bounds moves the child to the document root with `preserve_world: true` and applies the world drag delta (`UpdateNode`), preserving rotation and pointer grab offset. Dragging an in-flow instance descendant (`source.is_some()`, `0c3b5f7`) selects it without starting an uncommittable reorder gesture. Single-axis handle resize (`resize_axes`) omits `x`/`y` and unchanged dimensions so dragging one edge fixes only that axis.
- Inspector `Auto Layout` (on single-selected `Frame`s; removing layout atomically converts any `Hug` axes on the frame to `Fixed`) and `Sizing` (`Fixed`/`Hug`/`Fill` per axis, `Auto`/`Absolute` positioning locking/unlocking `X`/`Y`, nullable `Min`/`Max` width/height limits) dispatch through `Session::dispatch` and disable on `!canEdit()`.

**Materialized Components & Instances — normalize pass 4, overrides, guards, and UI (`crates/kyanbasu-core/src/{components.rs,document.rs,command.rs,session.rs,snapshot.rs}`, `crates/kyanbasu-render/src/stream.rs`, `ext/kyanbasu-native/src/bridge.rs`, `src/panels/{Inspector,Layers}.tsx`, `src/store/{editor,menu}.ts`).**
- **Model and commands (D17):** `create_component { ids, id?, name?, description? }` promotes one unlocked non-main `Frame` in place (retaining its ID) or wraps any other unlocked selection in a fitted unclipped `Frame` at the frontmost member's painter-order slot (`component: Some(ComponentDef { description })`). `create_instance { component, parent?, index?, x, y, id?, name? }` inserts an `Instance` root (`NodeKind::Instance` implements `children`/`children_mut`/`accepts_child`, analytic rounded clipping when `clip_content == true`, `visual_bounds`, and isolated container opacity in `stream.rs`), which pass 4 expands into real descendant `Node`s carrying `source: Some(source_id)`.
- **Pass 4 (`Document::sync_instances`):** `instance_order` topologically sorts outer instances along definition edges (never walking expanded copies), rejecting missing/non-main targets, direct or transitive cycles, and nesting depth `> 48` with `Validation { path: "component" }` before allocating descendants. Unchanged hierarchies use `matching_tree` with cached leaf properties; structural main edits reuse existing descendants by `source` ID across reparents/reorders, allocate fresh IDs for additions, and retire removed descendants. When an enclosing main depends on a newly modified inner instance, `unsettled` flushes `settle` before copying into outer consumers. Before settling reflowed trees, `sync_instances` (`b0f80a5`) captures pre-settle `Arc<Node>` pointers across touched root subtrees and restores `Arc::ptr_eq` wherever final `(parent, props)` match the pre-sync node, maintaining §4.3 normalize idempotence and clean `changed_ids`.
- **Overrides, compatibility, reset, and detach:** The outermost owning `Instance` (`Document::owner`) records field diffs (`track_fields`) keyed by immediate main source ID (or `component` for root overrides, excluding root `X`/`Y`), keeping overrides distinct across repeated nested instances inside the same main. Because overrides mutate real `Node`s, inline text editing (`BeginTextEdit`/`EditText`/`EndTextEdit` pinning `Content`), `Paint::Image` fills/strokes, `Node::image_refs` `.kyan` base64 embedding, and save-time `ImageStore` GC work without special-case ID translation. Replay (`components::fields`, `0c3b5f7`, `b0f80a5`) skips `CornerRadius` when a main shape flattens to `Path`, converts unsupported `Hug` to `Fixed` when `Layout` is removed, and clamps conflicting inherited `min_*`/`max_*` bounds to a single-sided local override until main bounds become compatible. `reset_overrides { ids, fields? }` clears all or selected `OverrideField`s across each target instance or descendant subtree. `detach_instance { ids }` (after `session.rs` settles preceding same-batch edits) converts top-level `Instance` roots to plain `Frame`s in depth order, clearing direct `source` links while preserving nested inner `Instance`s and rebasing their overrides onto the inner instances.
- **Structural guard, creation parent skip, U7 delete guard, and gate:** All nine structural edits inside an instance (`create_node` / `create_instance` / `move_nodes` into an instance-owned parent, `delete_nodes` / `duplicate_nodes` / `move_nodes` / `group_nodes` / `ungroup_nodes` / `flatten_nodes` / `boolean_nodes` / `create_component` on `source`-linked descendants, or `detach_instance` on a nested `source.is_some()` instance without its outer owner) fail with `Validation { path: "instance" }`. `Scene::frame_at` (`snapshot.rs:788`, `b0f80a5`) requires `item.node.source.is_none()` so creation tools (`Frame`, `Rectangle`, `Ellipse`, `Text`) skip materialized frames inside instances. Per §12 U7 (D19), `Document::guard_delete` rejects deleting a main component — or any ancestor container holding a main component — with `Validation { path: "component" }` while any live `Instance` remains outside the `delete_nodes` batch; deleting after detaching or deleting the main and all live instances together succeeds. All four commands inherit the default-deny exclusive-control gate (§4.8).
- **UI surfaces:** `Insert` menu (`Create Component` `Opt+Cmd+K` / `alt+cmd+k`, `Create Instance`, `Go to Main Component`, `Detach Instance`, `Reset Overrides`), `Layers` (`component` four-diamond and `instance` hollow-diamond expandable rows, plus a collapsible virtualized `Components` list sourced from all document mains independent of layer expansion with viewport-centered `Insert`), and Inspector `Main Component` (`Description`, `Create Instance`), `Instance` (`Go to Main`, owner `Detach`, subtree `Reset Overrides`), and `Create Component` controls. Every edit control and menu action disables on `!canEdit()`, while view-only `Go to Main` / `Insert -> Go to Main Component` (`set_selection` + `zoom_to_fit`) remains enabled for viewers during agent control.

**10k performance measurement and R12 verdict (`crates/kyanbasu-core/src/snapshot.rs:968-1078`).**
- Measured on Apple M4 Max (`rustc 1.100.1`, `--release`, 51 wall-clock samples, `1` main frame + `99` rectangle children + `99` materialized instances = `10,000` nodes, `cargo test --release -p kyanbasu-core --lib 10k -- --ignored --nocapture --test-threads=1`):
  - `Scene::build` (10k plain rectangles control, `rebuild_10k`): `1.436 ms` median at `f67b020` / `1.268–1.271 ms` on `b0f80a5` (`<= 2.0 ms` §4.10 budget: **pass**).
  - `Scene::build` (10k materialized components, `components_10k`): `1.789 ms` median (`1.890 ms` p95) at `f67b020` / `1.441–1.615 ms` median (`1.499–2.079 ms` p95) on `b0f80a5` (`<= 2.0 ms` §4.10 median budget: **pass**).
  - `Document::normalize` (isolated 99-copy fan-out propagation of a main child property edit): `1.673 ms` median (`1.727 ms` p95) at `f67b020` / `2.612–2.701 ms` median (`2.646–2.986 ms` p95) on `b0f80a5` with pre-settle root-subtree `Arc` capture; full `Session::dispatch` is `5.714 ms` median at `f67b020` / `6.117–6.661 ms` on `b0f80a5` (**exceeds** the `<= 0.5 ms` typical per-command normalize target at 99-copy 10k fan-out).
- **R12 decision:** Keep materialized instances (D17) for M1d. Virtual expansion in `Scene::build` is not required because `Scene::build` meets the `<= 2.0 ms` 10k budget while materialization preserves real node IDs for hit-testing, inline text editing, image/effect overrides, PNG export, and pointer-swap undo. R12 stays open for high fan-out main edits: narrowing pre-settle subtree `Arc` capture to trees containing layout frames or groups and adding incremental dirty-source indexing are the next steps before considering a representation switch.

## 12. Post-M1 live desktop GUI verification, fixes, and sign-off (`789b345`)

**Verification status and final gate counts (`768ae88..789b345`, 2026-12-24).** After the macOS host display was unlocked, the deferred M1a–M1d desktop checks in [reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md) ran against the real `apple-ship dev` AppKit/Metal window via `cua-driver`, live external MCP stdio clients, `Kyanbasu --cli`, and in-app Claude and Codex ACP sessions ([reviews/m1-live-verify-ab.md](reviews/m1-live-verify-ab.md), [reviews/m1-live-verify-cd.md](reviews/m1-live-verify-cd.md)). Six live desktop defects were fixed across `3af2cce`, `f73232d`, and `789b345`, independently re-verified on the live desktop (`/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1-live/verify-live-final.md`), and approved by adversarial review (`/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1-live/review-live-fixes.md`, 0 blocking findings) on `nsh 0.10.1` (`b799cb0`) and `rustc 1.100.1`:
- `cargo test --workspace`: **168 passed, 0 failed, 2 ignored** (`kyanbasu-core` lib 13 + 2 ignored `--release` 10k timing probes, `engine` 44, `images` 7, `inline` 6, `input` 43, `paths` 12; `kyanbasu-render` 36 including 35 offscreen Metal GPU pixel tests; `kyanbasu-agent` unit 2 + `e2e` 1; `kyanbasu-acp` unit 3 + `client` integration test 1).
- `cargo test --manifest-path ext/kyanbasu-native/Cargo.toml`: **4 passed, 0 failed**.
- `nsh check`: **clean** (0 type errors).
- `nsh test`: **31 TSX tests passed, 0 failed** (`App.test.tsx` 29 including `tests/MenuProbe.tsx`, `tests/ImeProbe.test.tsx` 2) plus 4 native Rust tests.
- `../acp-universe` (`06f8428`) `cargo test --workspace`: **44 passed, 0 failed** (0 commits in `06f8428..HEAD`).
- Lockfiles and fixtures: both `Cargo.lock` and `ext/kyanbasu-native/Cargo.lock` remain byte-identical to `7afe402`; committed fixtures `crates/kyanbasu-core/tests/fixtures/{m0-v1,m1a-v2,m1b-v3,m1c-v4}.kyan` remain untouched at versions 1–4.

**Live desktop defects found and fixed (`3af2cce`, `f73232d`, `789b345`).**
1. **Single-node selection geometry for rotated `Alt` centre-resize (`crates/kyanbasu-core/src/snapshot.rs:461-467`, `3af2cce`):** Reprojecting a single selected node's corners shifted fractional dimensions by floating-point roundoff and caused `tools.rs` to fall through from single-node resize to multi-node corner-anchored resize. `Scene` now copies `g.transform` and `g.size` directly for single-node selections (`2.842e-14 pt` live centre drift on a 75° fractional rectangle; regression `input::alt_resize_preserves_rotated_fractional_center`).
2. **Preserving Pen drafts and path point editing across `<Canvas>` blur/refocus (`crates/kyanbasu-core/src/tools.rs:302-310`, `3af2cce`):** `<Canvas>` emits `PointerCancel` on blur, which previously cleared `InputState.pen` and `InputState.points` between clicks. `PointerCancel` still cancels open gestures and drops transient `pen_down`/`pen_cursor`/modifiers while keeping placed Pen anchors and active `PointEdit` state (regression `input::canvas_refocus_between_pen_clicks_keeps_placed_anchors`).
3. **Physical `Option` shortcut letter recovery on `<Canvas>` (`ext/kyanbasu-native/src/canvas.rs:54-61`, `3af2cce`):** macOS AppKit reports Option-modified letters as composed characters (such as `å` for `Option+A`), preventing canvas `Alt+A/H/D/W/V/S` and `Alt+Shift+H/V` arrange shortcuts from matching. `canvas_key` recovers the physical letter from `code` (`Key{A,H,D,W,V,S}`) strictly when `alt && !key.is_ascii()` on `<Canvas>`, leaving `Option` character entry in Inspector fields and `<InlineSink>` untouched (regression `canvas::option_shortcuts_use_canvas_letters_only`).
4. **AppKit `<InlineSink>` text traits and inline `Edit -> Select All` (`App.tsx:26`, `src/store/menu.ts:76-82`, `3af2cce`):** `<InlineSink>` sets `autoCapitalize="none"` and `autoCorrect={false}` so AppKit does not capitalize lowercase input, and `Edit -> Select All` (`cmd+a`) routes `Kyanbasu.textInput(id, { start: 0, end: value.length })` while `<InlineSink>` is mounted (regression in `App.test.tsx` via `tests/MenuProbe.tsx`).
5. **AppKit IME index-0 preedit coalescing, raw-preedit blur cancellation, and same-frame caret ordering (`src/store/inline.ts`, `App.tsx:17-34`, `3af2cce` + `789b345`):** Because `nsh 0.10.1` strips the native marked-range offset before JS and AppKit can emit `onSelectionChange` either right before an edit in the same frame or already in post-edit string coordinates before `onChange`, `inlineEvents` defers idle selection delivery by one animation frame, discards pending selection updates on `compose()`/`cancel()`, drops uncommitted raw-preedit `input` on implicit blur/unmount, flushes pending pre-edit selections before `input()`, and detects post-edit AppKit carets by matching unchanged prefix/suffix bounds around the edit (3 unit regressions in `App.test.tsx`; verified live with Simplified Chinese Pinyin `SCIM.ITABC` at index 0 and zero-delay arrow/backspace/replacement bursts).
6. **Native `File -> Save As…` filename stem (`src/store/menu.ts:10-16`, `f73232d`):** `saveOptions` strips trailing `.kyan` suffixes (case-insensitive, with `"Untitled"` fallback) before calling `pickSavePath` so `NSSavePanel`'s `kyan` filter appends `.kyan` once instead of offering `Untitled.kyan.kyan` (regression in `App.test.tsx`).

**Checklist sign-off and honestly unverified host/driver items ([m1-architecture.md](m1-architecture.md) §11 R14).** Across the 40 items in [reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md), **21 rows are `[x]`** (every subcheck verified live on the unlocked desktop) and **19 compound rows remain `[ ]`** where specific subchecks were constrained by host configuration or GUI driver capabilities rather than simulated:
- **Host CJK IME input sources:** macOS enabled input sources on the host are `com.apple.keylayout.ABC` and Simplified Chinese Pinyin (`com.apple.inputmethod.SCIM.ITABC`); no Japanese IME input source is installed (System Settings untouched). Chinese Pinyin composition, candidate-window tracking under 30° rotation and 200% zoom, index-0 preedit, blur cancellation, and `busy` / `Stop` rollback were verified live; Japanese live IME composition remains unverified on this host.
- **GUI automation driver constraints:** `cua-driver` holds modifier keys across an entire pointer drag and delivers concurrent `Escape` presses after pointer release, leaving live mid-drag `Shift` toggling, mid-drag `Escape` cancellation (marquee, path point drag, flow reorder), and hardware trackpad pinch unverified on the live HID path (all covered by deterministic tests in `crates/kyanbasu-core/tests/input.rs`).
- **Telemetry and remaining sub-permutations:** 4× MSAA vs 1× path visibility switching was verified visually and against `--cli snapshot` / `export_png` without GPU sample-count instrumentation; remaining UI sub-permutations are recorded in [reviews/m1-live-verify-ab.md](reviews/m1-live-verify-ab.md) and [reviews/m1-live-verify-cd.md](reviews/m1-live-verify-cd.md).

## 13. M2a as built (`19c70cd`)

**Verification status and lockfile audit (`93e6c94..19c70cd`, 2026-12-24).** M2a implementation and adversarial headless QA passed at `19c70cd` (`../acp-universe` at `06f8428`, 44/44 workspace tests green) on default `nsh 0.10.1` (`b799cb0`) and `rustc 1.100.1`:
- `cargo test --workspace --locked`: **199 `#[test]` cases** plus the standalone `kyanbasu-acp` `tests/client.rs` integration process passed, **0 failed, 2 ignored** (`kyanbasu-core` lib 15 + 2 ignored `--release` 10k probes, `clipboard` 10, `engine` 52, `images` 15, `inline` 7, `input` 44, `paths` 12; `kyanbasu-render` 38 including 37 offscreen Metal GPU pixel tests on Apple M4 Max; `kyanbasu-agent` unit 2 + `e2e` 1 exercising all 18 MCP tools; `kyanbasu-acp` unit 3 + `client` 1).
- `cargo test --locked --manifest-path ext/kyanbasu-native/Cargo.toml`: **4 passed, 0 failed**.
- `nsh check`: **clean** (`0` type errors).
- `nsh test`: **40 headless TSX tests passed, 0 failed** (`App.test.tsx` 38, `tests/ImeProbe.test.tsx` 2) plus 4 native Rust tests.
- Lockfiles and manifest: M2a adds **zero** crates. Both `Cargo.lock` (`421` packages) and `ext/kyanbasu-native/Cargo.lock` (`396` packages) remain byte-identical to `7afe402` (`+0/-0`, single `wgpu 30.0.2`), and `nsh.json` is unchanged (`capabilities` omitted so `Clipboard` access is granted without manifest edits).
- Per [m2-architecture.md](m2-architecture.md) §12, live macOS AppKit/Metal verification (`apple-ship dev` + `cua-driver`) was deferred during M2a and executed in the post-M2 live session (§17; [reviews/m2-deferred-live-verify.md](reviews/m2-deferred-live-verify.md), [reviews/m2-live-verify-ab.md](reviews/m2-live-verify-ab.md)).

**Frozen v5 fixture and M1c/M1d review debt closed (`3f71699`).**
- `crates/kyanbasu-core/tests/fixtures/m1d-v5.kyan` was captured on the untouched v5 writer before schema v6 work (27 nodes covering Auto Layout `Hug`/`Fill`/`Wrap`/absolute positioning, materialized main + nested instance + field overrides, embedded PNG and JPEG `Paint::Image`, `layer_blur`, `background_blur`, text and path drop shadows, `evenodd` dashed `Path`, rotated `Group`, and `retired` tombstones).
- **M1c debt:** `Effects::area` (`crates/kyanbasu-render/src/scene/effects.rs:238-270`) intersects `Op::Push` and `Op::Shadow` intermediate texture allocations with visible parent bounds plus filter support, and `Op::Backdrop` (`effects.rs:355-368, 583-672`) clamps scissors to `dst.size` and skips empty regions (verified at 1× and 2× against uncropped full-resolution references in `offscreen::tests::effects::cropped_layers_match_full_resolution_reference`). `zune-jpeg` SOF header dimension-limit errors map to `Validation { path: "image.dimensions" }` (`crates/kyanbasu-core/src/image.rs:150-159`), image transforms reject entries that overflow `f32`, `StrokeColor`/`FillColor` on `Paint::Image` report missing color stops, and `StrokeAlign::Inside` centered mesh miter bounds are covered in `crates/kyanbasu-core/tests/images.rs:227-253`.
- **M1d debt:** `BooleanNodes` converts `SizingMode::Hug` axes to `Fixed` on the resulting `Path` (`crates/kyanbasu-core/src/document.rs`); nested instance detach preserves outer `Layout`/`ClipContent` overrides through shared `(Frame, Instance)` accessors (`components.rs`); `layout::text_axes` is shared with `snapshot.rs` so `Hug` text measures intrinsically mid-gesture; `AlignNodes`/`DistributeNodes`/`RotateNodes` suppress phantom `OverrideField::X`/`Y` on `Auto` flow children; handle-resizing a `Fill` `Group` switches changed axes to `Fixed` before scaling descendants (`tools.rs`); `PointEdit` survives `PointerCancel`; Inspector enables `Radius` and `FrameLayout` on `Instance` nodes and `eligibleComponent` allows promoting standalone instances (`src/panels/Inspector.tsx`, `src/store/editor.ts`); and `Edit -> Select All` cancels queued `rAF` inline selection updates (`cancelInlineSelection` in `src/store/{inline,menu}.ts`).

**R12 derived `DocIndex`, `DirtySet`, and 10k `normalize` timings (`eb07a72`, `1114ac8`).**
- `crates/kyanbasu-core/src/document_index.rs` adds draft-local `#[serde(skip)]` `Derived { index: OnceLock<Arc<DocIndex>>, dirty: DirtySet }` (excluded from `Document` equality). `DocIndex` maps `source_to_copies`, `component_to_instances`, `node_to_page`, and per-root `RootFlags { has_component, has_layout, has_group, has_path, has_auto_text }`.
- `Document::edit` records modified and inserted IDs in `dirty.nodes`. Structural commands, `UpdateNode` patches touching `layout` or `Text` sizing/dimensions, `PasteNodes`, `Document::open`, and `history::Entry::restore` call `invalidate_index()`.
- `Document::sync_leaves` (`crates/kyanbasu-core/src/components.rs`) propagates non-structural fixed-box leaf edits breadth-first across `source_to_copies` while respecting outer-owner override masks, falling back to full topological `sync_instances` whenever a reflowing root contains a main (`flags.has_component`, `1114ac8`) or copied source, path, bounded leaf, or auto-sized text. Pre-settle subtree `Arc<Node>` capture is guarded by `flags.reflows()` (`has_layout || has_group`), and `path::refit` plus `layout::measure_leaves` scope to `dirty.nodes` (full scan on `open`).
- **Verification and 10k timings:** Differential 32-stream proptest `document::differential::indexed_matches_full_scan` and `sibling_reflow_resizes_main_and_live_copy` (`crates/kyanbasu-core/src/document.rs:954-1019`) verify exact document JSON, `changed_ids`, and per-node `Arc::ptr_eq` parity against a full-scan oracle. Measured in `--release` on Apple M4 Max over 51 samples (`cargo test --locked --release -p kyanbasu-core --lib 10k -- --ignored --nocapture --test-threads=1` at `19c70cd`):
  - `components_10k` `Document::normalize`: **`55.083 µs` median** (`0.0551 ms <= 0.5 ms` budget, p95 `66.167 µs`; `48.292 µs` median on clean-load run at `6485c84`, vs `2.612–2.701 ms` in M1d `b0f80a5`).
  - `components_10k` `Scene::build`: **`1.70025 ms` median** (`<= 2.0 ms` budget, p95 `1.844292 ms`).
  - `components_10k` full `Session::dispatch`: **`4.279125 ms` median** (p95 `4.930208 ms`, vs `6.117–6.661 ms` in M1d `b0f80a5`).
  - `rebuild_10k` plain rectangles `Scene::build`: **`1.186458 ms` median**.

**Ticketed async `PreparedImage` pipeline (`ffbdf28`).**
- `ImageStore::prepare(encoded) -> ResultOf<PreparedImage>` (`crates/kyanbasu-core/src/image.rs:99`) validates size/dimensions, computes `sha256:<hex>`, and decodes PNG/JPEG inside `catch_unwind` strictly outside both `Session.editor` and `ImageStore` locks without inserting into `ImageStore`.
- `Session::image_ticket` (`crates/kyanbasu-core/src/session.rs:479`) checks exclusive control (rejecting `AgentKind::Acp` `path` imports with `UserOnly` before filesystem access) and snapshots `(origin, replace, expected_page, expected_generation, control_epoch, expected_rev)`. `ImageTicket::prepare` reads at most `MAX_IMAGE_BYTES + 1` bytes and decodes on a blocking worker (`nsh_core` `blocking` in `ext/kyanbasu-native/src/bridge.rs:564`, `tokio::task::spawn_blocking` in `crates/kyanbasu-agent/src/tools.rs:373`).
- `Session::commit_prepared_image` (`session.rs:566`) re-verifies `check_agent` (preserving `StoppedByUser`), `active_page`, `generation`, `control_epoch`, and fill-replacement `(selection, rev)`, validates pending hashes inside `apply_locked_prepared`, and calls `ImageStore::install` atomically on commit. Zero `.expect("just inserted")` sites remain, closing the Stop+Save prune race without leaking orphan blobs (`crates/kyanbasu-core/tests/images.rs:354-460`).

**Multi-Page schema v6, cross-page components, and Pages UI (`4d24757`, `c45985b`).**
- `CURRENT_VERSION` is `6` (`crates/kyanbasu-core/src/file.rs:14`). `Document.pages: Vec<Arc<Page>>` (`Page { id, name, roots, background }`, non-empty) replaces `Document.roots` while keeping one flat `Document.nodes` store and a shared `next_id` / `retired` ID namespace (`p<N>` allocation). `v5_to_v6` moves `document.children` into `Page 1`, advancing past any colliding node or retired `p<N>` IDs. All five committed fixtures (`m0-v1.kyan`..`m1d-v5.kyan`) migrate to v6 and round-trip with `Arc::ptr_eq` idempotence. `Document::validate_tree` enforces disjoint non-empty page partitions covering 100% of `Document.nodes` with `MAX_DEPTH = 48` (`document.rs:5`).
- `Command::SetActivePage` (`command.rs:338-361`) is `editor_only` and excluded from `changes_view` (controller-only per [m2-architecture.md](m2-architecture.md) §12 U1), saving and restoring session-only `EditorState.page_views` (`camera`, `selection`, `expanded`), auto-committing idle `text_edit`, and rejecting open gestures or IME composition with `Busy`.
- Document page commands (`crates/kyanbasu-core/src/{pages,document}.rs`): `create_page`, `rename_page` (`1..=128` trimmed chars), `reorder_page`, `duplicate_page` (remapping internal main/instance/override keys while keeping external cross-page links live), `delete_page` (rejecting the last page at `page` and any main referenced on surviving pages via U7 `guard_delete` at `component`, retiring deleted node and page IDs, and selecting the next or previous surviving page), and `set_page_background`, plus optional `page` targeting on `create_node`, `create_instance`, `move_nodes`, `paste_nodes`, and `import_image`.
- `history::Entry` (`crates/kyanbasu-core/src/history.rs:20-21, 71-75`) stores `pages: Option<[Vec<Arc<Page>>; 2]>` and `hint_page: Option<PageId>` so global `Undo`/`Redo` switches `active_page` to the affected page. `Session::scene` (`session.rs:461`) caches on `(Arc::as_ptr(&doc), active_page)` and builds on-demand `page_snapshot` projections for inactive-page `get_node`, `query_nodes`, and `export_png` (verified in Metal pixel test `offscreen::tests::inactive_page_viewport_has_its_own_background`).
- MCP and UI: `kyanbasu-agent` adds read-only `list_pages` (17th tool), `page` parameters on `get_document`, `query_nodes` (including `"*"`), and `export_png`, and `page_id` on `NodeInfo`. `src/panels/Layers.tsx` adds the collapsible `Pages` list (switch, `+`, double-click/pencil rename, up/down reorder, duplicate, guarded delete with inline blocking-instance status) and page badges on `Components`; `src/panels/Inspector.tsx` shows active page name and `Background` when selection is empty; cross-page `Go to Main` batches `set_active_page` when `canEdit()` and disables with a tooltip for viewers during agent control (`src/store/editor.ts:246-257`); and `ext/kyanbasu-native/src/bridge.rs` refreshes `layers` and `inspector` on same-`rev` page switches.

**`KYAN/1` clipboard, focus-reactive `Edit` menu, Finder drag-drop, context menu, and Z-order (`e4c5ca6`, `fe949cc`, `1114ac8`, `6485c84`, `19c70cd`).**
- **Clipboard codec (`crates/kyanbasu-core/src/clipboard.rs`):** `Session::copy_nodes` (also exposed as the 18th MCP tool `copy_nodes`, read-only and never touching the OS clipboard) serializes top-level targets in painter order with world-space root geometry and referenced base64 PNG/JPEG blobs into `"KYAN/1 "` + JSON (`<= 8 MiB` UTF-8, `<= 10,000` nodes). When copying a materialized nested `Instance` without its outer owning `Instance` (`promote_nested_instance`, `19c70cd`), `copy_nodes` walks the enclosing materialized instance chain, re-roots descendant `source` IDs by `k` hops into the copied instance's component subtree, and merges ancestor instance override masks onto the copied instance so pasted copies retain both outer-main and outer-instance overrides while staying live.
- **`Command::PasteNodes` and Cut safety:** `clipboard::prepare` validates tree invariants, `origin`, `MAX_DEPTH <= 48`, and `sha256:<hex>` digests while decoding embedded images via `ImageStore::prepare` outside locks. `Prepared::insert` allocates fresh IDs, places roots via `at`, `offset`, cumulative `(+16, +16)` same-page steps, or destination viewport center, reconnects copied or same-document mains, and detaches missing cross-document mains (plus nested instances under detached outer instances) into editable `Frame`s counted in `DispatchOk.detached_count` (§12 U3). When an outer main and its instance are pasted without an inner main (`6485c84`), the inner instance detaches to a `Frame` while keeping remapped `source` links to the copied outer main; root `Rotation` overrides on paired pastes are recorded after all pasted mains exist (`1114ac8`). `Session::finish_cut` deletes only after verified clipboard writeback (`copyCanvas` in `src/store/editor.ts:285-298`) and matching `(control, selection, rev)` under the editor mutex.
- **Focus-reactive `Edit` menu and paste order (`src/store/{focus,menu,editor}.ts`):** `inputFocus()` tracks focus across `<InlineSink>`, Inspector inputs, page rename, and Agent prompt. `applicationMenu` emits native `{ role: "cut" | "copy" | "paste" }` while any text input is focused or inline editing is active, and canvas `Cut`/`Copy`/`Paste`/`Duplicate` otherwise. `pasteCanvas` checks `KYAN/1 ` text first, then `Clipboard.readFiles()` (terminating on any non-empty file list so unsupported Finder copies such as PDFs or folders never fall through to Finder `public.tiff` icons or filenames, `1114ac8`), then `Clipboard.readImage()`, and finally non-empty plain text (`CreateNode` `AutoWidth` `Text` at `at` or viewport center).
- **Finder drag-drop (`App.tsx`, `src/store/editor.ts:300-338`, `crates/kyanbasu-core/src/session.rs:519-564`):** `<Canvas>` wires `onFileDragEnter`, `onFileDragLeave`, and `onFileDrop` with a `pointer-events-none` highlight gated on `canEdit()`. `dropImages` filters local `file://` `.png`/`.jpg`/`.jpeg` URIs, subtracts `canvas.measure().pagePosition` before `Kyanbasu.canvasTarget` world conversion (falling back to viewport center when `position` is omitted), and runs `Session::drop_images` on a worker thread (skipping symlinks/non-regular files via `symlink_metadata().is_file()` and corrupt files, rechecking the `ImageTicket`, and committing all valid images in one undoable `(+24, +24)` staggered batch).
- **Right-click context menu and Z-order (`src/store/{context_menu,menu}.ts`, `crates/kyanbasu-core/src/document.rs`):** `bring_to_front`, `bring_forward`, `send_backward`, and `send_to_back` (`Opt+Cmd+]`, `Cmd+]`, `Cmd+[`, `Opt+Cmd+[`) reorder top-level targets per page or parent in paint order — stable partition for front/back and single-sibling run shifts without reversal for forward/backward — while enforcing lock and `instance` structural guards. `<Canvas onContextMenu>` resolves promoted view hit and world anchor from one snapshot (`Kyanbasu.canvasTarget`), promotes unselected hits via `set_selection` before opening `Menu.popup(items, pagePosition)`, offers `Paste Here` on empty canvas, keeps `Copy` and same-page `Go to Main` available to viewers during agent control, and disables all mutating actions when `!canEdit()`.

## 14. M2b as built (`5a9932d`)

**Verification status and lockfile audit (`a7e8750..5a9932d`, 2026-12-24).** M2b implementation and adversarial headless QA passed at `5a9932d` (`../acp-universe` at `06f8428`, 44/44 workspace tests green) on default `nsh 0.10.1` (`b799cb0`) and `rustc 1.100.1`:
- `cargo test --workspace --locked`: **229 `#[test]` cases** plus the standalone `kyanbasu-acp` `tests/client.rs` integration process passed, **0 failed, 2 ignored** (`kyanbasu-core` lib 19 + 2 ignored `--release` 10k probes, `clipboard` 10, `constraints` 9, `engine` 53, `images` 15, `inline` 7, `input` 47, `o2` 3, `paths` 12; `kyanbasu-render` 48 including 47 offscreen Metal GPU pixel tests on Apple M4 Max with 0 skips; `kyanbasu-agent` unit 2 + `e2e` 1 exercising all 19 MCP tools; `kyanbasu-acp` unit 3 + `client` 1).
- `cargo test --locked --manifest-path ext/kyanbasu-native/Cargo.toml`: **4 passed, 0 failed**.
- `nsh check`: **clean** (`0` type errors).
- `nsh test`: **45 headless TSX tests passed, 0 failed** (`App.test.tsx` 43, `tests/ImeProbe.test.tsx` 2) plus 4 native Rust tests.
- Lockfiles and manifest (`c13594e`, [m2-architecture.md](m2-architecture.md) §12 U10): `crates/kyanbasu-core/Cargo.toml` wires already-locked `taffy = { version = "=0.16.1", default-features = false, features = ["std", "flexbox", "grid"] }` (matching `nsh-core 0.10.1` without `flexbox_balance`). `lockdiff.py` against `a7e8750` confirms `old=421 new=421 added=0 removed=0` on root `Cargo.lock` and `old=396 new=396 added=0 removed=0` on `ext/kyanbasu-native/Cargo.lock`, `DEPS-CHANGED` confined to `kyanbasu-core 0.1.0 ['taffy']`, zero version moves, and a single `wgpu 30.0.2`. Both lockfiles remained byte-identical across `c13594e..5a9932d`, and `nsh.json` is unchanged.
- Per [m2-architecture.md](m2-architecture.md) §12, live macOS AppKit/Metal verification (`apple-ship dev` + `cua-driver`) was deferred during M2b and executed in the post-M2 live session (§17; [reviews/m2-deferred-live-verify.md](reviews/m2-deferred-live-verify.md), [reviews/m2-live-verify-ab.md](reviews/m2-live-verify-ab.md)).

**Frozen v6 fixture, `taffy 0.16.1` Auto Layout migration, and R12 10k timings (`c13594e`).**
- `crates/kyanbasu-core/tests/fixtures/m2a-v6.kyan` was captured on the untouched v6 writer before layout or v7 schema edits (two pages `p1`/`p2` with custom page background, cross-page main + overridden instance, rotated in-flow rectangle, wrapping `Hug`/`Fill` and absolute badge, embedded PNG and JPEG `Paint::Image`, legacy `shadow`/`layer_blur`/`background_blur`, dashed `evenodd` `Path`, rotated `Group`, and `retired` tombstones).
- `crates/kyanbasu-core/src/layout.rs` replaces the M1d Flexbox solver with a shallow per-frame `taffy::LayoutPartialTree` and `taffy::LayoutFlexboxContainer`, invoking `taffy::compute_flexbox_layout` (`RunMode::PerformLayout`) in unrounded `f32` while storing `f64` node geometry (`1e-9` write guards). Rotated children continue to participate via parent-local AABB `extent` with `(extent - size) / 2` centre-pivot offset compensation; `compute_child_layout` re-measures unrotated wrapped `Fill`/capped `Text` nodes through Parley `Measure`; non-wrap cross-axis `Fill` sizes explicitly via `bound(n, b, cross_space)` so max-capped children honour `counter_align`; `resize_props` guards zero-extent 1D `Path` axes; and nested bottom-up `Hug` / top-down `Fill` settle waves preserve `Arc::ptr_eq` idempotence.
- **R12 release 10k timings (`5a9932d`, Apple M4 Max, 51 samples, `cargo test --locked --release -p kyanbasu-core --lib 10k -- --ignored --nocapture --test-threads=1`):**
  - `components_10k` `Document::normalize`: **`47.916 µs` median** (`0.0479 ms <= 0.5 ms` budget, p95 `58.167 µs`).
  - `components_10k` `Scene::build`: **`1.241542 ms` median** (`<= 2.0 ms` budget, p95 `1.405125 ms`).
  - `components_10k` full `Session::dispatch`: **`3.303917 ms` median** (p95 `3.506416 ms`).
  - `rebuild_10k` plain rectangles `Scene::build`: **`922.375 µs` median**.

**Schema v7 and `v6_to_v7` migration (`a58da84`).**
- `CURRENT_VERSION` is `7` (`crates/kyanbasu-core/src/{file,v7,model}.rs`). `v6_to_v7` recursively converts non-null `background_blur`, `shadow`, and `layer_blur` (in that order, hoisting `visible` onto the outer `Effect`) into `effects: Vec<Effect>` with deterministic IDs `"legacy_bg_blur"`, `"legacy_shadow"`, and `"legacy_layer_blur"`, deletes the three legacy keys, rewrites `"shadow" | "layer_blur" | "background_blur"` entries in `Instance.overrides` to `OverrideField::Effects` (deduplicated into `BTreeSet<OverrideField>`), and initializes `blend_mode` (`"pass_through"` on `frame | group | instance`, `"normal"` on leaves per [m2-architecture.md](m2-architecture.md) §12 U5), `flip_x: false`, `flip_y: false`, `constraints: { horizontal: "start", vertical: "start" }`, `layout_grids: []`, and `page.guides: []`.
- All six committed fixtures (`m0-v1.kyan`..`m2a-v6.kyan`) migrate to v7, save, and reopen with exact node equality and `Arc::ptr_eq` `normalize` stability (`layout::tests::migrations`, `file::legacy_effect_overrides_collapse_and_preserve_hidden_entries`); `version: 0` or `> 7` (`version: 99`) fails with `Validation { path: "version" }`.

**`O(2)` reflection transforms (`flip_x`, `flip_y`, `det = ±1`, `a58da84`, `db913b8`).**
- `NodeInit` adds `flip_x: bool` and `flip_y: bool` (omitted when false), composing `orientation() = R(rotation) · S(flip_x ? -1 : 1, flip_y ? -1 : 1)` about the local box centre (`crates/kyanbasu-core/src/geometry.rs`). `Affine::decompose_o2()` factors any orthogonal transform into `(angle_deg, reflected)` (`det < 0 => ((-b).atan2(-a).to_degrees(), true)`), and `NodeInit::set_orientation` preserves `flip_y` across basis changes so reparenting or ungrouping does not introduce spurious overrides.
- `Command::FlipNodes { ids, axis }` (`Shift+H` / `Shift+V` on canvas and in `Arrange` when no text input is focused, plus Inspector flip buttons) toggles the local flip flag and reflects multi-selection world centres across the union world AABB centre. `move_nodes { preserve_world: true }`, `group_nodes` / `ungroup_nodes`, `rotate_nodes` (multiplying `by` by `parent_world.det().signum()`), `path::refit`, `BooleanNodes` (baking operand `O(2)` transforms into path curves and resetting container-only `PassThrough`, `layout_grids`, and flips), `KYAN/1` clipboard copy/paste, `rotated_resize_patch`, quantized world-angle resize cursors (`cursor_handle` in `tools.rs` and `ext/kyanbasu-native/src/canvas.rs`), and `scene.wgsl` axis-aligned `OUTLINE` pixel snapping (`transpose(affine)`) all preserve reflected geometry (`crates/kyanbasu-core/tests/o2.rs`). Per [m2-architecture.md](m2-architecture.md) §12 U4, text glyphs mirror visually under `det = -1` and drop/inner shadow `(x, y)` offsets remain node-local (verified on Metal in `reflected_clip_sdf_mesh_image_and_text` and `mirrored_glyphs_and_local_shadow_reflect_together`).

**Classic Constraints (`a58da84`, `3b29d23`, `5a9932d`).**
- `Constraints { horizontal, vertical }` (`Start | End | Both | Center | Scale`, default `Start`/`Start`, mutated via `set_constraints { ids, horizontal, vertical }`) applies recursively outer-to-inner to direct children whenever a `Frame` or `Instance` resizes (`crates/kyanbasu-core/src/constraints.rs`). Auto Layout flow children are skipped; `Absolute` children remain eligible.
- Per D10, interactive handle drags evaluate against `draft.gesture_start` baseline dimensions (preventing irreversible `0.01 pt` clamp collapse when shrinking and dragging back out, supporting mid-drag `Cmd` bypass toggles even at a stationary pointer, and falling back to `self.nodes` when resizing an `Instance` created inside an open gesture, `5a9932d`). Scripted and Inspector `update_node` resizes evaluate from the pre-patch node (`ignore_constraints: true` bypasses).
- `Document::project_constraints` (`crates/kyanbasu-core/src/components.rs:433-491`, `3b29d23`) projects synced descendant geometry top-down from each source parent's dimensions to the resized copy's dimensions in both full `sync_instances` and fast-path `sync_leaves` without recording phantom overrides (scaling inherited `Path` curves from source dimensions), while `constraint_bypass` pins only divergent `X`/`Y`/`Width`/`Height` fields when `Cmd` or `ignore_constraints` holds child geometry fixed. Inspector `Constraints` (`src/panels/Inspector.tsx:246`, `5a9932d`) supports direct children of both `Frame` and `Instance` parents and displays a flow-managed explanation when disabled by Auto Layout.

**Canonical `effects` stack, hybrid `InnerShadow`, and W3C 16 Blend Modes + `PassThrough` (`db913b8`, `0c2b146`).**
- `NodeInit.effects: Vec<Effect>` (`crates/kyanbasu-core/src/v7.rs`, mutated as an atomic ordered array via `set_effects { id, effects }` or `update_node` and tracked as one `OverrideField::Effects` mask) accepts up to `16` entries with unique per-node IDs (`valid_id`), `visible` (default `true`), and `EffectKind = DropShadow | InnerShadow | LayerBlur | BackgroundBlur` (at most one `LayerBlur` and one `BackgroundBlur` per node including hidden entries, `0.0..=256.0` radius; `Group` accepts only `LayerBlur`). `NodeInit.blend_mode: BlendMode` defaults to `PassThrough` on `Frame`, `Group`, and `Instance` and `Normal` on leaves (leaves reject `PassThrough` with `Validation { path: "blend_mode" }`), supporting all 16 W3C compositing modes (`Normal`, `Multiply`, `Screen`, `Overlay`, `Darken`, `Lighten`, `ColorDodge`, `ColorBurn`, `HardLight`, `SoftLight`, `Difference`, `Exclusion`, `Hue`, `Saturation`, `Color`, `Luminosity`).
- **Paint order and `visual_bounds`:** Effects composite in stage order — `background_blur`, `drop_shadow`s (in array order), fills, `inner_shadow`s (in array order), stroke, then `layer_blur` over the subtree. `Scene::build` (`snapshot.rs`) expands `visual_bounds` by the maximum extent of visible local `drop_shadow`s per world axis before `layer_blur`; `inner_shadow`s never expand `visual_bounds`.
- **Hybrid `InnerShadow` (D5, `crates/kyanbasu-render/src/{stream.rs,scene.wgsl}`, `scene/effects.rs`):** `sizeof(Instance)` stays `112 B` (`stream.rs:76`), packing local `[shadow.x, shadow.y]` into `Instance._pad[0..2]` for `INNER_SHADOW = 8` on opaque non-image SDF primitives (`0` extra passes, matching rasterized insets within `<= 3` LSB on Metal). Translucent leaves (`opacity < 1.0`) with visible inner shadows open an isolated `Op::Push` layer so node opacity applies once (`0c2b146`). `Text`, `Path`, and `Paint::Image`-filled nodes emit one shared `Op::Mask` (`item.stroke_bounds()`, `0c2b146`) across all `Op::Shadow` and `Op::InnerShadow` (`-shadow.spread` erosion + separable Gaussian blur + `1 - blurred.a` inset inside `orig_mask`), replacing the stroke-inclusive mask with fill-only coverage before `Op::InnerShadow` when both fill and stroke exist (while promoting stroke-only silhouettes so stroke-only paths receive inner shadows) and releasing at `Op::EndMask`.
- **W3C 16 Blend Modes and direct fast-path preservation (`stream.rs:256-299`, `scene/{effects.rs,effects.wgsl}`):** When every visible node uses its direct blend default (`PassThrough` on containers, `Normal` on leaves) without blurs, raster shadows, or translucent isolation, `stream.ops` remains empty and `SceneRenderer::draw` runs the direct 1×/4× MSAA pass untouched. Explicit `Normal` on a container isolates child blend modes from the enclosing backdrop. Non-`Normal` `Op::Pop` copies only `blurred ∩ parent` at parent resolution in `<= 2048×2048` tiles via `copy_texture_to_texture` and composites through premultiplied W3C functions in `effects.wgsl` (verified on Metal across all 16 modes × 16 alpha pairs × `Rgba8Unorm`/`Bgra8Unorm` × 1×/2× against an independent `f64` CPU reference within `<= 1` LSB and `0` `rgb > a` violations in `offscreen::tests::effects::stack::w3c_premultiplied_formats_and_scales`).

**Smart Guides, snapping, 20 pt GPU Rulers, `Page.guides`, and Frame Layout Grids (`7555e58`, `5a9932d`).**
- **View options and viewer gate:** `EditorState.view_options` (`ViewOptions { snapping: true, smart_guides: true, snap_grids: true, show_rulers: false, show_layout_grids: true }`) updates through `Command::SetViewOptions` in `Command::changes_view()` (`crates/kyanbasu-core/src/command.rs:351-360`). Human viewers can toggle `View` menu checks (`Rulers` `Shift+R`, `Layout Grids` `Ctrl+G`, `Snap to Geometry`, `Smart Guides`, `Snap to Grids`) during agent control without advancing `rev` or recording undo entries.
- **Snapping and `query_snap` (`crates/kyanbasu-core/src/snap.rs`, `crates/kyanbasu-agent/src/tools.rs`):** `SnapDrag` indexes active-page direct siblings, parent frame bounds, persistent `Page.guides` (gated on `show_rulers && snapping`, `5a9932d`), and visible parent `Frame.layout_grids` (gated on `show_layout_grids && snap_grids`, projected onto rotated and reflected frame-local axes). Interactive moves, handle resizes, and creation drags attach within `5` view pt and release beyond `8` view pt, detect equal gaps across adjacent siblings sharing transverse overlap, clear latches while `Cmd` is held, yield to Auto Layout flow reorder, and prioritize geometry/guide latches over conflicting grid snaps. Read-only `query_snap { page?, ids, delta, handle?, zoom? }` exposes the same solver as the 19th MCP tool without requiring control or mutating editor state.
- **Persistent `Page.guides` and `Frame.layout_grids`:** `set_page_guides { id, guides }` (`Page.guides: Vec<RulerGuide { id, axis, position }>`, cloned on `duplicate_page`) and `set_layout_grids { id, grids }` (`Uniform { id, size, offset, color, visible }`, `Columns` / `Rows { id, count: 1..=256, gutter, margin, align, size?, color, visible }`) persist in v7 `.kyan` files with `Arc` swap undo. With `show_rulers` enabled, pressing in the `20 pt` top/left ruler strips (or within `3` view px of a guide in `Tool::Select`) opens a `"Ruler Guide"` drag gesture and deletes the guide if released over a ruler strip; `ZoomToFit` reserves `20 pt` at the top and left when rulers are visible.
- **1× GPU overlay rendering (`crates/kyanbasu-render/src/stream/guides.rs`):** All editor guides render in the 1× `ui` pass using a dedicated `256×256` `Labels` glyph atlas (`overlay_numbers` for `"0123456789.-"`) whose generation counter is isolated from cached scene glyph masks: world-space `LayoutGrid` bands clipped by each owning Frame's analytic rounded `ClipGpu` and density-culled when `band * zoom < 4 px`, `#ff3366ff` Smart Guide lines, end markers, and numeric distance pills, selection/hover handles, `#00aaddff` page guides, and `20 pt` adaptive `1/2/5×10^k` GPU rulers. When `DrawOptions.overlays == false` (`export_png`), the entire `ui` pass is skipped (`offscreen::tests::guides`).

## 15. M2c as built (`1dfca23`)

**Verification status and `+1/-0` `svgtypes` lockfile audit (`94e0a94..1dfca23`, 2026-12-24).** M2c implementation and adversarial headless QA passed at `1dfca23` (`../acp-universe` at `06f8428`, 44/44 workspace tests green) on default `nsh 0.10.1` (`b799cb0`) and `rustc 1.100.1`:
- `cargo test --workspace --locked`: **247 `#[test]` cases** plus the standalone `kyanbasu-acp` `tests/client.rs` integration process passed, **0 failed, 2 ignored** (`kyanbasu-core` lib 23 + 2 ignored `--release` 10k probes, `clipboard` 10, `constraints` 9, `engine` 55, `images` 15, `inline` 10, `input` 48, `o2` 3, `paths` 12, `svg` 5; `kyanbasu-render` 51 including 49 offscreen Metal GPU pixel tests on Apple M4 Max with 0 skips + 2 unit tests; `kyanbasu-agent` unit 2 + `e2e` 1 exercising all 23 MCP tools; `kyanbasu-acp` unit 3 + `client` 1).
- `cargo test --locked --manifest-path ext/kyanbasu-native/Cargo.toml`: **4 passed, 0 failed**.
- `nsh check`: **clean** (`0` type errors).
- `nsh test`: **48 headless TSX tests passed, 0 failed** (`App.test.tsx` 46, `tests/ImeProbe.test.tsx` 2) plus 4 native Rust tests.
- Lockfiles and manifest (`fe30f75`, [m2-architecture.md](m2-architecture.md) §12 U6): `crates/kyanbasu-core/Cargo.toml` adds exact pins for already-locked `roxmltree = "=0.21.3"` (`+0`) and `unicode-segmentation = "=1.14.0"` (`+0`) plus `svgtypes = "=0.16.2"` (`+1`). `lockdiff.py` across `94e0a94..1dfca23` confirms `old=421 new=422 added=1 removed=0` on root `Cargo.lock` and `old=396 new=397 added=1 removed=0` on `ext/kyanbasu-native/Cargo.lock`, `ADDED svgtypes 0.16.2`, `DEPS-CHANGED` confined to `kyanbasu-core 0.1.0 ['roxmltree', 'svgtypes', 'unicode-segmentation']`, zero version moves, and a single `wgpu 30.0.2`. Only stage-0 commit `fe30f75` touched either lockfile (`aa2d72f`, `cc68c9e`, `bee9318`, and `1dfca23` touched neither), and `nsh.json` is byte-identical.
- **R12 release 10k timings (`1dfca23`, Apple M4 Max, 51 samples, `cargo test --locked --release -p kyanbasu-core --lib 10k -- --ignored --nocapture --test-threads=1`):**
  - `components_10k` `Document::normalize`: **`64.625 µs` median** (`0.0646 ms <= 0.5 ms` budget, `7.74×` margin, p95 `78.25 µs`).
  - `components_10k` `Scene::build`: **`1.90425 ms` median** (`<= 2.0 ms` budget, p95 `2.127125 ms`).
  - `components_10k` full `Session::dispatch`: **`4.714459 ms` median** (p95 `5.151375 ms`).
  - `rebuild_10k` plain rectangles `Scene::build`: **`1.17725 ms` median**.
- Per [m2-architecture.md](m2-architecture.md) §12, live macOS AppKit/Metal verification (`apple-ship dev` + `cua-driver`) was deferred during M2c and executed in the post-M2 live session (§17; [reviews/m2-deferred-live-verify.md](reviews/m2-deferred-live-verify.md), [reviews/m2-live-verify-cd.md](reviews/m2-live-verify-cd.md)).

**Frozen v7 fixture, schema v8, and `v7_to_v8` migration (`fe30f75`).**
- `crates/kyanbasu-core/tests/fixtures/m2b-v7.kyan` (`version: 7`, `39,597` B, without `spans` or `export_presets`) was captured on the untouched v7 writer before v8 structs landed, preserving `Page.guides`, a 4-entry `effects` stack (`drop_shadow`, `inner_shadow`, `layer_blur`, `background_blur`), `BlendMode::Multiply`, `flip_x && flip_y` `O(2)` transforms, `Frame.layout_grids`, `Constraint::Both`, and 2 embedded images.
- `CURRENT_VERSION` is `8` (`crates/kyanbasu-core/src/file.rs:14, 198-219`). `v7_to_v8` initializes `export_presets: []` on every node and `spans: []`, `italic: false`, `underline: false`, and `strikethrough: false` on `"text"` nodes. All seven committed fixtures (`m0-v1.kyan`..`m2b-v7.kyan`) migrate to v8, save, and reopen with exact node and full-`Document` equality plus `Arc::ptr_eq` `normalize` stability (`layout::tests::migrations`); `{"version": 99}` fails with `Validation { path: "version" }`.

**Rich Text Spans, `unicode-segmentation` grapheme safety, Parley selection, and Typography UI (`fe30f75`, `aa2d72f`).**
- `NodeKind::Text` (`crates/kyanbasu-core/src/model.rs`) adds canonical sorted, non-overlapping, coalesced `spans: Vec<TextSpan { start, end, style }>` (`<= 4,096` spans over Unicode scalar offsets) alongside node-level `italic`, `underline`, and `strikethrough` flags. `TextSpanStyle` carries optional `font_family`, `font_size`, `font_weight`, `italic`, `underline`, `strikethrough`, `letter_spacing`, `line_height`, and `#rrggbbaa` `color`.
- `crates/kyanbasu-core/src/rich.rs` enforces `unicode-segmentation` extended grapheme cluster stops across `validate`, `format`, `splice`, and `project`, rejecting mid-ZWJ (`👨‍👩‍👧‍👦`) or mid-combining-sequence range endpoints with `Validation { path: "range" }`. `rich::splice` walks a single monotonic `stops(content).peekable()` iterator across pre-edit, inserted (inheriting the left-neighbor span overlaid with `TextEdit.pending`), and post-edit spans so combining or regional-indicator joins across edit seams never overlap or split clusters. `TextEdit::update` (`crates/kyanbasu-core/src/inline.rs:63-111`) snaps `SetTextSelection` and `EditText` offsets to grapheme stops in the direction of travel.
- `Command::FormatText { id, start, end, style }` overlays `style` on `[start, end)` standalone or inside an active `text_edit` on `id` without closing the session, updates `TextEdit.pending` (serialized in `get_editor_state`) when `start == end` at an active collapsed caret, and returns `Busy { gesture_label: "Edit text" }` during IME composition (`session.rs:1082-1084, 1188-1193`). `OverrideField` adds `TextSpans`, `Italic`, `Underline`, and `Strikethrough`; `components.rs:39-46` calls `rich::project` whenever `Content` and `TextSpans` override masks diverge between main and copy.
- `TextService` (`crates/kyanbasu-core/src/text.rs`) feeds `spans` into Parley 0.14 `ranged_builder` (hashing canonical spans into `LayoutKey`), emits local-space underline and strikethrough `SHAPE` bars at `y = (gr.baseline() - offset) as f64` (`text.rs:321`, converting y-up font metrics to y-down canvas coordinates), and serves effective style runs through read-only MCP `get_text_runs { id }`. Same-node pointer input during `text_edit` (`crates/kyanbasu-core/src/tools.rs:281-334`) uses Parley `Cursor::from_point` for click/drag selection, double-click word selection, triple-click line selection, and `Cmd+B` / `Cmd+I` / `Cmd+U` toggles. `<InlineSink>` (`App.tsx:40-46`, `src/store/focus.ts`) preserves non-empty selections on blur so Inspector mixed-state `Typography` controls (`src/panels/Inspector.tsx:350-436`) can format active ranges while disabling mutations during IME composition or `!canEdit()`.

**Dual-slot premultiplied `Rgba8Unorm` Color Emoji atlas and 1-draw-call batching (`aa2d72f`, `1dfca23`).**
- `@group(1)` (`crates/kyanbasu-render/src/{atlas.rs,scene.rs,scene.wgsl,stream.rs}`, `scene/images.rs`, `stream/guides.rs`, [m2-architecture.md](m2-architecture.md) §3 D6 / §12 U7) binds `@binding(0) atlas` (`R8Unorm` / `Paint::Image`), `@binding(1) atlasSampler`, and `@binding(2) colorAtlas` (`Rgba8Unorm`, lazy `1024²` pages with a permanent `1×1` transparent `fallback` view and a shared `8 MiB` `CACHE_BYTES` LRU eviction/trim budget across scene, UI `Labels`, and `Images`). `sizeof(Instance)` remains `112 B`.
- `GlyphFrame::run` (`atlas.rs:416-460`) queries Swash `0.2.11` with `&[Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit), Source::Outline]` under `Format::Alpha`, packing `Content::Mask` into 4-bin subpixel `R8Unorm` pages and `Content::Color` (`sbix` Apple Color Emoji, `CBDT`, `COLRv0`) at `bin = 0` into `Rgba8Unorm` pages with a 1 px transparent gutter. `premultiply_color_row` (`atlas.rs:499-522`, `1dfca23`) preserves already-premultiplied `Source::ColorOutline(_)` (`COLRv0`) pixels while premultiplying straight `Source::ColorBitmap(_)` (`sbix`/`CBDT`) RGBA8 channels via `((u16::from(*c) * a + 127) / 255) as u8`.
- `Batch` (`stream.rs`) tracks `(mono_page: Option<usize>, color_page: Option<usize>)`, coalescing shapes, monochrome glyphs, `COLOR_GLYPH` quads, and underline/strikethrough bars into **1 GPU draw call** (`batches.len() == 1`), while mask-mode (`camera.pad.x == 1.0` in `scene.wgsl`) outputs `vec4f(rgba.a * coverage)` so color emoji cast accurate drop and inner shadows (verified on Metal across all 6 `(Rgba8Unorm | Bgra8Unorm) × (1× | 2× | 1.6×)` combinations with `0` `rgb > a` violations in `offscreen::tests::text::emoji_mixed_batch_decorations_and_shadow_masks`).

**Snapshot SVG Export, bounded editable SVG Import, and desktop SVG exchange (`cc68c9e`, `bee9318`).**
- **SVG Export (`crates/kyanbasu-core/src/svg/export.rs`, `crates/kyanbasu-render/src/svg.rs`, MCP `export_svg`):** Pure-Rust deterministic XML writer over an immutable `RenderSnapshot` (active or named page; whole page or `viewport | node | rect` region). Preserves `O(2)` `matrix(a b c d e f)` transforms, `path::outline` asymmetric corner radii, `StrokeAlign::Inside` (`<clipPath>` + `2×` width) and `Outside` (`<mask>` + `2×` width), `userSpaceOnUse` linear and radial gradients, stacked `<use>` multi-fills, embedded base64 PNG/JPEG `Fill`/`Fit`/`Crop`/`Tile` `<pattern>`/`<image>` paints, `<clipPath>` frames, W3C `mix-blend-mode`, `<filter>` shadow/blur chains and CSS `backdrop-filter` (annotated with `data-kyanbasu-effects` and `data-kyanbasu-stroke` for lossless round-trip), semantic `<text>`/`<tspan>` by default, and optional `outline_text: true` via `SvgOutlines` (Swash vector `<path>` glyph outlines plus unpremultiplied inline `data:image/png;base64,` `<image>` elements for color emoji), returning `{ svg, width, height, rev, warnings }`.
- **Bounded editable SVG Import (`crates/kyanbasu-core/src/svg/{mod,security,import,style}.rs`, MCP `import_svg`):** Parses strictly outside editor locks on a blocking worker (`Session::svg_ticket` + `ImportSvg::prepare` + `Session::commit_prepared_svg`, rechecking control, `active_page`, `generation`, and `control_epoch`). `security::check` (`svg/security.rs`) enforces R9 bounds ahead of `skip_unsupported`: `roxmltree` `allow_dtd: false`, zero processing instructions, no `<script>`, `<foreignObject>`, `on*` event attributes, or `http:`/`https:`/`file:`/`javascript:`/`@import`/external `url(...)` values (allowing only `#id` fragment references and `<image>` `data:image/(png|jpeg);base64,`), `<= 8 MiB` UTF-8, `<= 50,000` XML and reference-expanded nodes, element depth `<= 48`, `MAX_USE_DEPTH = 16`, unique XML `id`s, and a `64 MiB` attribute/text/style/reference expansion cap. `import::parse` maps `<svg>` -> `Frame`, `<g>` -> `Group`, `<rect>` -> `Rectangle` (with radii), `<circle>`/`<ellipse>` -> `Ellipse`, `<path>`/`<polygon>`/`<polyline>`/`<line>` -> `Path`, `<text>`/`<tspan>` -> `Text` + `spans`, and local `<defs>` gradients/clips/`<use>`, baking non-uniform or skewed shape transforms into `Path` geometry via `kurbo::Affine` and validating the full `clipboard::Prepared` tree before single-step undoable insertion.
- **Desktop menus, Finder drop, and clipboard `<svg>` paste (`src/store/{menu,editor}.ts`, `App.tsx`, `ext/kyanbasu-native/src/bridge.rs`):** `File -> Export SVG…` saves the active page as semantic SVG (available to viewers during agent control); `Insert -> SVG…` imports via `Kyanbasu.importSvg`; `imagePath` and `Session::drop_images` accept `.svg` alongside `.png`/`.jpg`/`.jpeg` for mixed Finder drag-drop and Finder file clipboard paste (`+24/+24` world stagger in one `"Drop files"` undo step); and `pasteCanvas` checks trimmed `<svg` clipboard XML right after `"KYAN/1 "` and ahead of `Clipboard.readFiles()` and `Clipboard.readImage()`.

**Per-node Export Presets, staged `export_batch`, and ACP `user_only` enforcement (`bee9318`).**
- `NodeInit.export_presets: Vec<ExportPreset>` (`model.rs:1000-1007`, `<= 16` presets per node with unique `[A-Za-z0-9_-]{1,64}` `id`, `format: png | svg`, `scale: 0.5..=8.0`, `suffix` rejecting `/`, `\`, `..`, and control characters, and `outline_text: bool`) mutates atomically via `Command::SetExportPresets { id, presets }`, tracks as one `OverrideField::ExportPresets` instance override, and renders in Inspector `Export` (`src/panels/Inspector.tsx:766-796`; `Export…` remains enabled whenever presets exist, including for viewers during agent control).
- `crates/kyanbasu-agent/src/batch.rs` (`export_batch` MCP tool, bringing the server to **23 MCP tools** with `import_svg`, `export_svg`, and `get_text_runs`): pins a single `RenderSnapshot` revision across multi-page jobs (`session.project(root, Some(page))`), requires an existing absolute `directory` without `..`, sanitizes stems and suffixes (`<= 255` B), preflights case-folded (`to_uppercase().to_lowercase()`) collisions across both existing directory entries and batch targets before staging any files, renders PNGs (`Offscreen::render_png`) and scaled SVGs (`export_scaled_svg`, scaling outer `width`/`height` while preserving `viewBox`), and publishes atomically through `Session::write_files` (`NamedTempFile::new_in` + `sync_all` + `persist` with control/epoch recheck).
- **ACP `user_only` gate (`crates/kyanbasu-agent/src/tools.rs:284-290`, `crates/kyanbasu-core/src/session.rs:1735-1790`):** `ServerHandler::call_tool` rejects `AgentKind::Acp` calls to `export_batch` unconditionally (including `{}`) and any `import_svg` or `export_svg` carrying `path` (even alongside `data` or malformed sibling arguments) with `user_only` prior to parameter deserialization or filesystem access.

## 16. M2d as built (`01a73f5`)

**Verification status, `+0/-0` lockfile audit, and R12 10k re-verification (`480712c..01a73f5`, 2026-12-24).** M2d implementation (`3d29ddb`, `2773977`, `e4116c0`, `01a73f5`) and adversarial headless QA passed at `01a73f5` (`../acp-universe` at `06f8428`, 44/44 workspace tests green) on default `nsh 0.10.1` (`b799cb0`) and `rustc 1.100.1`:
- `cargo test --workspace --locked`: **259 `#[test]` cases** plus the standalone `kyanbasu-acp` `tests/client.rs` integration process passed, **0 failed, 2 ignored** (`kyanbasu-core` 202 passed: lib 29 + 2 ignored `--release` 10k probes, `clipboard` 10, `constraints` 9, `engine` 55, `images` 15, `inline` 10, `input` 48, `o2` 3, `paths` 12, `svg` 5, `variants` 6; `kyanbasu-render` 51/51 including 49 offscreen Metal GPU pixel tests on Apple M4 Max with 0 skips + 2 unit tests; `kyanbasu-agent` unit 2 + `e2e` 1 exercising all **25 MCP tools**; `kyanbasu-acp` unit 3 + `client` 1).
- `cargo test --locked --manifest-path ext/kyanbasu-native/Cargo.toml`: **4 passed, 0 failed**.
- `nsh check`: **clean** (`0` type errors).
- `nsh test`: **52 headless TSX tests passed, 0 failed** (`App.test.tsx` 50, `tests/ImeProbe.test.tsx` 2) plus 4 native Rust tests.
- Lockfiles and manifests: M2d adds **zero** crates (`+0/-0`). Both root `Cargo.lock` (`422` packages) and `ext/kyanbasu-native/Cargo.lock` (`397` packages) remain byte-identical to `fe30f75` (single `wgpu 30.0.2`), and `nsh.json` plus every `Cargo.toml` manifest are untouched across `480712c..01a73f5`.
- **R12 release 10k re-verification (`01a73f5`, Apple M4 Max, 51 samples, `cargo test --locked --release -p kyanbasu-core --lib 10k -- --ignored --nocapture --test-threads=1`):**
  - `components_10k` `Document::normalize`: **`59.708 µs` median** (`0.0597 ms <= 0.5 ms` budget, `8.37×` margin, p95 `72.666 µs`; `67.708 µs` median / p95 `89.042 µs` in independent review run; O(1) `variables.is_empty()` skip in Pass 5).
  - `components_10k` `Scene::build`: **`1.215292 ms` median** (`<= 2.0 ms` budget, p95 `1.304208 ms`).
  - `components_10k` full `Session::dispatch`: **`3.304291 ms` median** (p95 `3.430125 ms`).
  - `rebuild_10k` plain rectangles `Scene::build`: **`1.000417 ms` median**.
- Per [m2-architecture.md](m2-architecture.md) §12, live macOS AppKit/Metal verification (`apple-ship dev` + `cua-driver`) was deferred during M2d and executed in the post-M2 live session (§17; [reviews/m2-deferred-live-verify.md](reviews/m2-deferred-live-verify.md), [reviews/m2-live-verify-cd.md](reviews/m2-live-verify-cd.md)).

**Frozen v8 fixture, schema v9, and `v8_to_v9` migration (`3d29ddb`, `crates/kyanbasu-core/src/file.rs:13, 224-255`).**
- `crates/kyanbasu-core/tests/fixtures/m2c-v8.kyan` (`version: 8`, `50,648` B) was captured on the untouched v8 writer before v9 schema edits, preserving rich text ZWJ emoji (`🎨🚀👨‍👩‍👧‍👦`) spans, imported editable SVG frames/groups/paths/clips, per-node PNG and SVG `export_presets`, multi-page `guides`, `layout_grids`, 4-kind `effects`, `BlendMode::Multiply`, `O(2)` flips, classic constraints, 2 embedded images, cross-page overridden instance, and `retired` tombstones.
- `CURRENT_VERSION` is `9`. `v8_to_v9` initializes `document.variables = {"collections": [], "variables": {}}`, `page.mode_overrides = {}`, `node.{mode_overrides, bindings, prop_bindings} = {}`, `node.slot_id = null`, `frame.component_set = null`, `main.{properties, variant_values} = {}`, and `instance.prop_values = {}` prior to `#[serde(deny_unknown_fields)]` deserialization. All eight committed fixtures (`m0-v1.kyan`..`m2c-v8.kyan`) migrate to v9, save, reopen node-for-node identically, and pass second-normalize `Arc::ptr_eq` stability (`layout::tests::migrations`); `version: 0` or `> 9` fails with `Validation { path: "version" }`.

**Design Tokens / Variables & Modes, Normalize Pass 5, and undoable detach-on-delete (`3d29ddb`, `01a73f5`, `crates/kyanbasu-core/src/variables.rs`, `variables/target.rs`, `history.rs`).**
- `Document.variables: Arc<VariableStore>` (`collections: Vec<VariableCollection>`, `variables: BTreeMap<VariableId, Variable>`) snapshots in `history::Entry.variables: Option<[Arc<VariableStore>; 2]>` for O(1) pointer-swap undo and redo (`history.rs:21, 73-74, 115-117`).
- Supports `Color("#rrggbbaa")`, `Number(f64)`, `String(String)`, and `Boolean(bool)` plus typed `Alias(VariableId)` across every collection mode (`MAX_ALIAS_DEPTH = 16`). `VariableStore::validate` memoizes shared diamond DAG tails and rejects cycles, cross-type aliases, or chains exceeding 16 hops at `Validation { path: "variable" }`. Adding modes to an existing collection (`update_variable_collection`) seeds new mode values from the collection's previous `default_mode`.
- **Mode inheritance and bindings (D12, U8):** `Page.mode_overrides` and `NodeInit.mode_overrides` (valid on `Frame` and `Instance`, tracked as `OverrideField::ModeOverrides`) resolve top-down (`collection.default_mode` -> `Page.mode_overrides` -> closest ancestor `Frame`/`Instance.mode_overrides`). `NodeInit.bindings: BTreeMap<BindTarget, VariableId>` covers all 20 typed `BindTarget` slots (`fill_color:i`, `stroke_color`, `effect_color:id`, `width`, `height`, `min_width`, `max_width`, `min_height`, `max_height`, `corner_radius:0..3`, `opacity`, `stroke_width`, `font_size`, `line_height`, `letter_spacing`, `layout_gap`, `layout_counter_gap`, `layout_padding:0..3`, `text_content`, `visible`). Binding `text_content` on a `Text` node with non-empty `spans` (or calling `format_text` while `text_content` is bound) fails symmetrically at `Validation { path: "binding" }`. Direct property edits (`update_node`, `edit_paint`, `edit_text`, `set_effects`) auto-unbind only mutated targets (`BindTarget::changed`), while `FlattenNodes` and `BooleanNodes` strip incompatible `CornerRadius`, `Layout*`, and `Text*` bindings (`01a73f5`).
- **Normalize Pass 5 (`Document::resolve_bindings`):** Executes after Pass 4a (`sync_instances`) and before `settle`, returning in O(1) when `variables.variables.is_empty()`. Walks `DocIndex.bound_nodes` scoped to dirty root trees, writes resolved values into `node.props` only when changed without mutating `Instance.overrides`, and captures pre-settle `originals` on reflowing trees for `Arc::ptr_eq` idempotence.
- **Undoable detach-on-delete (`delete_variable`, `delete_variable_collection`):** Flushes pending same-batch normalization first (`session.rs:1378-1382`), materializes broken alias edges into per-mode literals on surviving tokens, detaches direct and transitive alias bindings while preserving last resolved values on every subtree, clears removed collection `mode_overrides`, and restores exact `Arc<VariableStore>` and bindings on `Undo`.

**Frame-backed Component Sets, Variants, Component Properties, and Normalize Pass 4a (`2773977`, `01a73f5`, `crates/kyanbasu-core/src/{variants,components,clipboard}.rs`).**
- **Frame-backed `ComponentSet` and U7 delete guard (D13, U9):** `NodeKind::Frame` adds `component_set: Option<ComponentSetDef { description, variant_axes, default_variant, properties }>` (`0` new `NodeKind` and zero renderer shader or pipeline changes; the optional dashed purple canvas border was omitted). Direct children are main `Frame`s (`ComponentDef { description, variant_values, properties }`) with complete unique tuples across `variant_axes`. `create_component_set` wraps `>= 2` unlocked mains into a `Hug` Auto Layout frame (`gap: 16`, inferring tuples from `Axis=Value` names, explicit `axes`, or a single `Variant` axis). `delete_component_set`, `delete_nodes`, and `delete_page` share U7 `guard_delete`, rejecting deletion at `Validation { path: "component" }` when any child variant main has a surviving external instance.
- **Component Properties and single-writer enforcement:** Sets and standalone mains define `Boolean`, `Text`, and `InstanceSwap { default, preferred }` properties (`define_component_property`, `remove_component_property`), bound on authored main descendants via `prop_bindings` (`visible`, `text_content`, `instance_component`) and assigned on instances via `Instance.prop_values` (`set_instance_property`, `reset_instance_properties`). Direct `update_node`, `edit_text`, or `bind_variable` writes to an exposed field on an instance copy fail at `Validation { path: "instance" }`, and binding both a variable and a component property to the same authored field fails at `Validation { path: "prop_bindings" }`.
- **Pass 4a sync and swap-slot ownership (`01a73f5`):** `swap_edges` includes default and active `InstanceSwap` targets in topological `instance_order`, rejecting cycles and completed component dependency depths `> 48` (`MAX_COMPONENT_DEPTH`) at `Validation { path: "component" }`. During `sync_instances`, `project_properties` applies `Boolean` visibility, `Text` content (projecting `spans` onto grapheme boundaries via `rich::project`), and `InstanceSwap` main selection while `slot_fields` (`components.rs:94-108`) preserves slot placement, `O(2)` transforms, constraints, variable bindings, and `mode_overrides` across selected-main `nested_swap` sync, direct or wrapped `copy_nodes` (`clipboard.rs:57-79`), and outer `DetachInstance`. Cross-document or detached `PasteNodes` and `MoveNodes` prune out-of-scope `prop_bindings`, standalone `variant_values`, and unavailable `InstanceSwap` references (`clipboard.rs:365-391, 454-475`, `variants.rs:146-162`).
- **3-tier variant override transfer (`set_instance_variant`):** Merges partial axis `values` onto the active tuple and transfers overrides and swap-slot subtrees across `PropId` bindings -> explicit `slot_id` -> unambiguous `(name, kind)`. Default `on_unmapped: "drop"` preserves matched overrides and reports unmapped keys in `DispatchOk.warnings`; `on_unmapped: "reject"` fails atomically at `Validation { path: "overrides" }`.

**25-tool MCP surface and Variables/Variants UI (`3d29ddb`, `2773977`, `e4116c0`, `01a73f5`, `crates/kyanbasu-agent/src/tools.rs`, `src/panels/{Variables,Variants,Inspector,Layers,Toolbar}.tsx`).**
- `kyanbasu-agent` adds read-only `get_variables` and `get_component_set` (returning structured `Validation { path: "component_set" }` on non-set nodes) alongside all 16 variable/mode and component-set/property `dispatch` commands, bringing the server to **25 MCP tools** (`crates/kyanbasu-agent/tests/e2e.rs`). All 16 new mutating commands inherit the default-deny exclusive-control gate (`crates/kyanbasu-core/tests/engine.rs:85-103`).
- `Toolbar.tsx` adds the **Variables** sidebar toggle (`Variables.tsx`: collections, modes, default mode, and `Color`/`Number`/`String`/`Boolean` literals and aliases). `Inspector.tsx` shows page **Modes** when nothing is selected, frame/instance **Modes** (`Auto (inherited)` or explicit mode), **Variable bindings** (13 primary `BindTarget` slots in UI; all 20 via MCP/CLI), and `Variants.tsx` (**Component Set** axes/values/default, **Variant values**, **Component Properties**, **Component slot** `Slot ID` + property exposure, and instance **Variant** axis/combination pickers with inline `DispatchOk.warnings` status + **Properties** / **Reset Properties**). `Layers.tsx` renders expandable `componentSet` rows and inserts `defaultVariant` from `Components`; `Insert` and context menus add `Combine as Variants`. Every mutating control gates on `!canEdit()` while active-page `Go to Main` remains enabled for viewers (`App.test.tsx:1360-1559`).

## 17. Post-M2 live desktop GUI verification, fixes, and sign-off (`b1b6cfa`)

**Verification status, final gate counts, and R12 10k timings (`f954e85..b1b6cfa`, 2026-12-24..25).** On the unlocked Apple M4 Max macOS host (`Mac16,5`, 40 GPU cores, 48 GiB, macOS 27.2.1 `26B131`, `rustc 1.100.1`, `nsh 0.10.1` `b799cb0`, `cua-driver 0.57.0`, dual `2.0×` displays), the M2a–M2d desktop checklist in [reviews/m2-deferred-live-verify.md](reviews/m2-deferred-live-verify.md) ran against live `apple-ship dev` AppKit/Metal windows, Finder drag-drop and pasteboard, Quick Look SVG previews, real external `--mcp` stdio clients, `Kyanbasu --cli`, and in-app Claude ACP sessions ([reviews/m2-live-verify-ab.md](reviews/m2-live-verify-ab.md), [reviews/m2-live-verify-cd.md](reviews/m2-live-verify-cd.md)). Four live desktop defects were fixed with regression tests across `e1ef183`, `a051e5b`, `3414b86`, and `b1b6cfa`, independently re-verified on the live window (`/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-live/verify-live-final.md`), and approved by 3-round adversarial review (`/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-live/review-live-fixes.md`, 0 blocking findings):
- `cargo test --workspace --locked`: **`260` `#[test]` cases** plus the standalone `kyanbasu-acp` `tests/client.rs` integration process passed, **0 failed, 2 ignored** (`kyanbasu-core` **203 passed**: lib 29 + 2 ignored `--release` 10k probes, `clipboard` 10, `constraints` 9, `engine` 55, `images` 15, `inline` 10, `input` 49 including `ruler_shortcut_preserves_the_canvas_tool`, `o2` 3, `paths` 12, `svg` 5, `variants` 6; `kyanbasu-render` **51/51** including 49 offscreen Metal GPU pixel tests on Apple M4 Max + 2 unit tests, 0 skips; `kyanbasu-agent` unit 2 + 25-tool MCP `e2e` 1; `kyanbasu-acp` unit 3 + `client` 1).
- `cargo test --locked --manifest-path ext/kyanbasu-native/Cargo.toml`: **4 passed, 0 failed**.
- `nsh check`: **clean** (`0` type errors).
- `nsh test`: **56 headless TSX tests passed, 0 failed** (`App.test.tsx` 54, `tests/ImeProbe.test.tsx` 2) plus **4 native Rust tests**.
- `../acp-universe` (`06f8428`) `cargo test --workspace`: **44 passed, 0 failed** (0 commits or tracked diffs in `06f8428..HEAD`).
- Lockfiles, manifest, and fixtures: root `Cargo.lock` (`422` packages) and `ext/kyanbasu-native/Cargo.lock` (`397` packages) remain byte-identical to `fe30f75` (`+0/-0`, single `wgpu 30.0.2`); `nsh.json` and all eight committed fixtures (`crates/kyanbasu-core/tests/fixtures/m0-v1.kyan`..`m2c-v8.kyan`) remain byte-identical to `f954e85`.
- **Final host `--release` R12 10k timings (`b1b6cfa`, Apple M4 Max, 51 samples, `cargo test --locked --release -p kyanbasu-core --lib 10k -- --ignored --nocapture --test-threads=1`):**
  - `components_10k` `Document::normalize`: **`68.459 µs` median** (p95 `83.25 µs <= 0.5 ms` budget, `7.3×` margin in `verify-final/r3/automated-gates.log`; **`55.583 µs` median** / p95 `63.167 µs`, `9.0×` margin on clean-load review run).
  - `components_10k` `Scene::build`: **`1.578875 ms` median** (p95 `1.924583 ms <= 2.0 ms` budget; **`1.216625 ms` median** / p95 `1.391959 ms` clean-load).
  - `components_10k` full `Session::dispatch`: **`4.277375 ms` median** (p95 `5.091292 ms`; **`3.264125 ms` median** / p95 `3.489125 ms` clean-load).
  - `rebuild_10k` plain rectangles `Scene::build`: **`1.0545 ms` median** (**`934.542 µs` median** clean-load).

**Live desktop defects found and fixed (`e1ef183`, `a051e5b`, `3414b86`, `b1b6cfa`).**
1. **`Shift+R` ruler toggle preserving active canvas tool (`crates/kyanbasu-core/src/tools.rs:478`, `e1ef183`):** Pressing `Shift+R` triggered `View -> Rulers` while also reaching `<Canvas>` key capture and arming `Tool::Rectangle`. Guarding `"r" if !m.shift => Tool::Rectangle` keeps the active tool unchanged on `Shift+R` while unshifted `R` still selects Rectangle (regression `input::ruler_shortcut_preserves_the_canvas_tool`).
2. **Rapid typing caret-echo suppression in `<InlineSink>` (`src/store/inline.ts:87-97`, `App.tsx:19, 34`, `e1ef183`):** Echoing `{ start, end }` to `selectedRange` on every native `value` update moved AppKit's caret behind queued keystrokes during zero-delay typing bursts. `inlineRange()` omits `selectedRange` when `value` changes and forwards initial and explicit selection updates (regression in `App.test.tsx:1561-1570`; verified live with 36-char 0 ms bursts and rapid `Cmd+A` replacements).
3. **Inline pointer hit pass-through and user-edit `<Canvas>` focusability (`App.tsx:31`, `ext/kyanbasu-native/src/canvas.rs:114-126, 166-168`, `a051e5b` + `3414b86`):** Clicking or multi-clicking on `<Canvas>` during inline editing caused AppKit to resign `<InlineSink>` onto a focusable `gpu_view()` before `on_press_down` reached core (closing `text_edit` and translating the node on drag), while `<InlineSink>`'s `16×20 pt` frame could intercept double/triple-clicks at the caret. `<InlineSink>` now carries `pointer-events-none`, and `Canvas` sets `.focusable(move || !editing.get())` where `editing` tracks `control == Controller::User && text_edit.is_some()`, preserving viewer `<Canvas>` focus during agent turns (regression in `App.test.tsx:1572-1615`; verified live on `16 pt` and `12°` rotated `40 pt` wrapped rich text).
4. **Same-range Inspector return and coalesced-release `<Canvas>` focus restoration (`src/store/inline.ts:3-21`, `App.tsx:24, 42, 59-80`, `3414b86` + `b1b6cfa`):** After focusing an Inspector field (`Size` + `Cmd+A`) or the Agent composer with an active inline text range, clicking back onto the same range on `<Canvas>` left `inlineInput()` unchanged without refocusing `<InlineSink>`, while coalesced `Touch(Start) -> PressDown (EndTextEdit) -> Touch(End)` turns cleared press state before `bridge.rs` published `inlineInput().id == ""` and `.focusable(true)`. Canvas wrapper `onTouchCapture` now refocuses `sink` on inside presses, and `inlineRestore` keeps a token-guarded restoration pending for one animation frame across `endPress()`, cancels only on active-edit `onBlur` (`inlineInput().id === id`, ignoring late unmount blurs after `Escape` or outside clicks), and bumps the token on `Escape` (regressions in `App.test.tsx:1617-1683`; verified live across 5/5 consecutive fast outside-click + `R` trials and Inspector/Agent focus transitions).

**Checklist sign-off and honestly unverified host/driver items.** Across the 55 items in [reviews/m2-deferred-live-verify.md](reviews/m2-deferred-live-verify.md), **24 rows are `[x]`** (every subcheck verified live with on-disk AppKit/Metal artifacts) and **31 compound rows remain `[ ]` (`**Partial.**`)** where specific subchecks were bounded by host hardware, installed fonts/IMEs, GUI driver limits, or UI scope rather than simulated:
- **Display scale (`2.0×` only):** Both attached screens (built-in Retina and external LG HDR 4K) report `backingScaleFactor = 2.0`; no `1×` non-Retina display surface was available (1× rendering is covered by offscreen Metal pixel tests in `kyanbasu-render`).
- **Host `COLRv0` fonts and CJK IME input sources:** No `COLRv0` table font is installed in standard macOS font directories (`sbix` Apple Color Emoji was verified live on Metal and in SVG export; `COLRv0` vs bitmap premultiplication parity is covered by `atlas::color_atlas_premultiplies_only_bitmap_strikes`). Enabled macOS input sources are `com.apple.keylayout.ABC` and Simplified Chinese Pinyin (`com.apple.inputmethod.SCIM.ITABC`, verified live across styled ranges, ZWJ family deletion, composition formatting block, cancellation, and agent takeover); no Japanese IME source is installed (System Settings untouched).
- **GUI automation driver limits and partial sub-permutations:** `cua-driver` holds one modifier set per pointer drag (preventing live mid-drag `Cmd` transitions; held-`Cmd` vs unheld drags and deterministic `crates/kyanbasu-core/tests/{constraints,input}.rs` tests passed). Collapsed-caret pending style (`format_text` with `start == end`) has no dedicated UI trigger outside core/MCP, and remaining partial UI sub-permutations (such as full UI-only component-property authoring, photographic JPEG Finder clipboard comparison alongside the verified `224×128` PNG, exact Stop overlap with worker image decode, and exhaustive per-control viewer enumeration) are documented inline in [reviews/m2-deferred-live-verify.md](reviews/m2-deferred-live-verify.md), [reviews/m2-live-verify-ab.md](reviews/m2-live-verify-ab.md), and [reviews/m2-live-verify-cd.md](reviews/m2-live-verify-cd.md).
