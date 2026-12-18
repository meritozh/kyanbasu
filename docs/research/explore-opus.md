# Kyanbasu M0 — architecture proposal (node: explore-opus)

Path abbreviations: `REG` = `~/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae` (the 0.10.0 crates the app will compile). `UP` = `/private/tmp/nsh-upstream`. UP is a fork feature branch (HEAD `b8ebeef`), not the v0.10.0 tag. I `cmp`-ed every engine file I cite: `nsh-gpu/src/lib.rs`, `nsh-core/src/gpu.rs`, `nsh-platform-macos/src/gpu_view.rs` and `nsh-engine/src/shader_frame.rs` are identical. `nsh-engine/src/gpu.rs` (15 changed lines, including the adapter power preference) and `nsh-core/src/element/ambient.rs` (media-session and file-dialog APIs) differ, so all code is cited from REG. Citations marked (input-agent) come from a research subagent's reading of REG and were not opened by me. UP `website/` pages may describe behaviour newer than 0.10.0, so claims that rest only on them are marked (web-doc).

Toolchain observed: `nsh 0.10.0 (138a434)`, `rustc 1.100.1`, `apple-ship 0.1.0`. nsh-gpu needs rust-version 1.97 (REG/nsh-gpu-0.10.0/Cargo.toml).

---

## 0. First principles: what is irreducible

1. **One owner of truth.** The document plus editor state is mutated by two writers: the human through the UI and input, and agents through MCP. Both must go through one serialized command path. So the owner must be plain `Send` Rust. nsh signals are engine-thread only and not `Send` (stranger skill `references/rust.md:663-673`; `mixed.md:291`), and the MCP server cannot run on the engine thread.
2. **The renderer is on another thread, and only reads.** `GpuRenderer: Send + 'static` runs on the `nsh-gpu-views` thread (REG/nsh-engine-0.10.0/src/gpu.rs:733). It needs a consistent, immutable view of the scene: a snapshot, never a lock held across `render`.
3. **The agent needs everything the human sees.** That covers geometry, text bounds, hit-testing and pixels. Layout and hit-testing therefore live in the core, not in the renderer or TSX. Pixels come from an offscreen path that does not depend on the view being visible.
4. **Latency budget.** Input reaches the renderer in about 1–2 display frames at best: main → engine → commit → main → render thread → next display-link tick (input agent's trace of `REG/nsh-engine-0.10.0/src/lib.rs:172-179`; macOS `gpu_view.rs:7-17`). So input must not also pay a JS hop.

Hidden premises I reject:
- **"Document state is a gpuView prop."** JSON props work for a handful of scalars. A whole document re-serialized per change and re-parsed in `set_prop` is O(document) per edit, and the document would then be owned by JS.
- **"Input goes TSX → Rust."** A Rust `#[component]` can host the gpuView and receive input natively.
- **"Agent ⇒ HTTP server."** Every MCP client can launch a stdio process; not all of them speak streamable HTTP.

---

## 1. State → renderer

### Verified mechanics
- **Props.** They are JSON. Each change is a `Command::Props(id, Vec<(Arc<str>, Option<JsonValue>)>)` sent over an `mpsc` to the render thread (REG/nsh-engine-0.10.0/src/gpu.rs:402-409). That thread drains every queued command, then renders one round of frames (`gpu.rs:828-831`), calling `renderer.set_prop` per prop (`gpu.rs:906-916`).
- **The factory is a closure.** `registry.gpu_renderer(name, make: impl Fn() -> R + Send + Sync)` or Rust `gpu_view().renderer(make)` (REG/nsh-gpu-0.10.0/src/lib.rs:413-441). It can therefore capture an `Arc<Session>`, which is a non-JSON channel.
- **Waking from any thread.** `GpuContext::waker()` returns a `GpuWaker` (`lib.rs:184-187`; `GpuWaker: Send + Sync` is tested at `lib.rs:472`). It "marks the view dirty and wakes the host's frame clock" and becomes a no-op after the renderer is replaced or the view is removed (`lib.rs:111-145`). `prepare` is called per mount with a fresh waker (`gpu.rs:899`), so the waker must be re-registered on every `prepare`.
- **Frame pacing.** A frame renders only when props, size or scale changed, or while `animating()` (`lib.rs:40-42`). A late frame is skipped, not waited for (`lib.rs:8-11`).
- **Size cap.** Frames are at most `MAX_SIDE = 4096` px a side; beyond that the scale is lowered (`REG/nsh-engine-0.10.0/src/shader_frame.rs:7`, `gpu.rs:635-648`).
- **No panic isolation.** `renderer.render` is called without `catch_unwind` (`gpu.rs:1094`; no `catch_unwind` anywhere in `gpu.rs`). A renderer panic unwinds the render thread that serves every GPU view of the surface.

### Options
| | Mechanism | Strength | Cost / risk | Right when |
|---|---|---|---|---|
| **A. JSON props** | TSX passes the document (or a diff) as a prop; the renderer parses it in `set_prop` | Zero glue; works with TSX-owned state | O(doc) serialize + mpsc + parse per change; JS owns the document, violating "one Rust mutation path"; agent writes would need to round-trip into JS | Tiny scenes, or view-only props |
| **B. Shared Rust session + snapshot swap + waker** (recommended) | `Session { editor: Mutex<Editor>, published: ArcSwap<RenderSnapshot>, views: Mutex<Vec<GpuWaker>> }`. Every commit builds a new immutable `Arc<RenderSnapshot>` (persistent and structurally shared), stores it, and calls `wake()` on each view. `render()` does `published.load()`. | O(changed nodes) per commit; the renderer never blocks the writer; the agent thread, export path and tests read the same snapshot | One extra dependency (`arc-swap`, or `Mutex<Arc<_>>`); waker re-registration on `prepare` | Any scene size; required for an agent writer off the engine thread |
| **C. Engine-thread actor** | `Editor` lives on the engine thread (non-`Send`). Agent calls are posted via a channel and answered with a oneshot. | Signals update in the same turn | Agent calls stall while the engine is busy; headless CLI/export needs an engine; the renderer still needs a snapshot | An app with no off-thread writers |

**Recommendation: B.**

**Per-frame cost.**
- `render()` loads one `Arc` and compares `snapshot.rev` with the GPU cache's revision.
- Instance data is cached per node, keyed by `(node_id, node_rev)`. Only changed nodes are re-encoded into the instance buffer (`queue.write_buffer` on dirty ranges).
- Camera changes upload one uniform. A pan or zoom does not re-encode nodes, because world→clip is done in the vertex shader.
- With thousands of nodes this means one `Arc` load, an O(dirty) upload and a handful of draw calls.

**Consistency.**
- A snapshot is immutable and tagged with `rev = log seq`, so a frame never mixes two commits.
- Several commits between two frames collapse into the latest snapshot.
- Snapshot nodes use `Arc<NodeData>` in a persistent map (e.g. `im`/`rpds` `HashMap`, or `Vec<Arc<Node>>` plus a dirty set), so publishing is O(changed).

**What props still carry.** Only view-local UI flags such as `showPixelGrid` or `debugOverlay`. Nothing that the document or editor owns.

**Panic hardening.** Wrap the renderer's own `render` body in `std::panic::catch_unwind` and draw an error frame instead, because one panic kills every GPU view of the surface (above).
- This works natively: the generated host workspace sets `panic = "abort"` only for `[profile.web]` and `[profile.web-dev]` (`~/Develop/omnia/.nsh/rust/Cargo.toml:14-20, 165-171`), and "natively a panic is caught" (`mixed.md:463`).
- Never set `panic = "abort"` in the app's own release profile.

---

## 2. Input

All citations from REG 0.10.0 unless noted.

- **Input reaches a gpuView like any View.**
  - Core: `Kind::GpuView => ViewKind::View` (`nsh-core-0.10.0/src/core/mod.rs:348`, input-agent).
  - Rust: `impl Interactive for $name {}` on every host element, `GpuView` included (`nsh-core-0.10.0/src/element/host.rs:135`, verified); `gpu_view()` at `host.rs:738` (verified).
  - TSX: `GpuViewProps = Omit<ViewProps,"ref"> & … & NativeEventHandlers<E>` (`nsh-js-0.10.0/src/platform_modules.rs:973`, input-agent).
  - Pitfall: do not name a renderer event `wheel`, `pinch` or `mouseMove`, because it would be shadowed as a view prop (`platform_modules.rs:794-805`, input-agent).
- **Pointer.**
  - There is no `onPointerDown`. The press/drag path is touch/responder: `.on_touch` / `.claim_touches` (`builder.rs:2327, 2338`). A responder stays pressed until release even outside the view, which gives capture (UP `website/docs/touch-and-gestures.md:465`, web-doc).
  - Hover uses `.on_mouse_move` (`builder.rs:2116`); moves are throttled to 8 ms (`nsh-engine-0.10.0/src/lib.rs:179`).
  - `onMouseUp` has no capture (UP `website/elements/index.md:249`, web-doc).
  - Click count comes from `PressEvent.clickCount` (`ops.rs:955-967`, input-agent).
  - Only the left button produces touches. Right-click is `onContextMenu`.
  - Responder `modifiers` are frozen at press time. Read live modifiers from `on_mouse_move` (which fires during drags) or from key events (macOS `input.rs:4153`).
- **Wheel and trackpad pan.** `WheelEvent {position, pagePosition, delta{x,y}, deltaMode: "points"|"lines", modifiers}` (`nsh-core-0.10.0/src/js/host.rs:655-666`). On macOS `precise = event.hasPreciseScrollingDeltas()` (`nsh-platform-macos-0.10.0/src/input.rs:4451-4456`). There is no phase, and momentum arrives as plain wheel events.
- **Pinch.** `PinchEvent {position, delta (fractional scale change), phase: start|move|end, modifiers}` (`js/host.rs:668-680`; `builder.rs:2147`). It comes from `magnifyWithEvent:` on macOS. The nearest listener takes it and nothing zooms natively (`js/host.rs:850`). Rotation drives only an animated value, so it is not needed for M0.
- **Keyboard.** `.on_key_down` (`builder.rs:2195`) gives `KeyEvent {key, code, modifiers{control, alt, shift, platform(=Cmd)}, repeat, …}` (`js/host.rs:570-582`). Keys go to the focused view, so the canvas must be `.focusable(true)` (`builder.rs:2728`) and must not carry `onPress` (input agent: macOS `input.rs:~1624`; not re-verified by me). App-wide shortcuts come from `keymap.bind("mod+z", …)` and menus from `Menu.setApplicationMenu` in `nsh/desktop` (UP `website/modules/nsh.md:3254-3296`, `nsh-desktop.md:1101-1200`, both web-doc: verify against `.nsh/types` after `nsh init`).
- **Cursor.** `.cursor(impl IntoReactive<Cursor>)` (`nsh-core-0.10.0/src/element/style.rs:3237`) is reactive, so bind it to a `hover_cursor` signal (resize arrows, crosshair, grab). The cursor is per view, not per pixel.
- **Coordinates and scale.**
  - Event `position` is in **points, local to the view, y down, transforms undone** (`js/host.rs:657`, verified; flipped view at macOS `view.rs:886`, input-agent).
  - The renderer's pixels-per-point is `GpuFrame::scale()` (`nsh-gpu lib.rs:354-366`). It can be lower than the backing scale because of the 4096 cap: a 2560-pt-wide canvas on a 2× display renders at 1.6×.
  - So: **keep the camera in points**, set `world = cam.inv() * pos_pt`, and in the renderer `pixel = pos_pt * frame.scale()`. Never use the window's scale.
  - Under `Core::set_ui_scale` the points differ (input agent: `core/ui_scale.rs`). It is 1.0 by default; assert this in M0.

**Where input handling lives (recommended).** The canvas is a **Rust `#[component] Canvas`** registered in the native module and used from TSX as `<Canvas class="flex-1" />`. It builds:

```rust
gpu_view().renderer({ let s = session.clone(); move || CanvasRenderer::new(s.clone()) })
  .focusable(true).claim_touches(..).on_touch(..).on_mouse_move(..).on_wheel(..)
  .on_pinch(..).on_key_down(..).cursor(move || cursor.get())
```

- Handlers run as Rust closures on the engine thread, with no QuickJS hop. They translate events into a core `InputEvent` and call `session.input(ev)`.
- **The tool state machine and hit-testing live in `kyanbasu-core`.** That covers Select/Move/Resize/Marquee/Create(Rect|Ellipse|Text|Frame)/Hand, plus the space-to-pan modifier.
- Hit-testing runs on CPU against document geometry: reverse z-order, AABB pre-filter, then exact shape test (rounded rect or ellipse SDF ≤ tolerance/zoom), and handle hit-zones in screen space. A linear scan is fine for M0 up to about 10k nodes; an R-tree comes later.
- Because it is in the core, the agent can call `hit_test`, tests can drive the same machine with synthetic `InputEvent`s, and the renderer stays pure.
- Wheel: `deltaMode == points` without Cmd/Ctrl pans; with Cmd/Ctrl, or for line deltas with Cmd, it zooms about the cursor. Pinch zooms about `position` by `(1 + delta)`.
- The alternative of TSX handlers calling `Kyanbasu.input(ev)` works, but adds a JS hop per move. Keep it only as a fallback.

**Text editing (a gpuView has no caret or IME).**
- On double-click of a Text node, or Enter on a selected one, the tool machine enters `EditingText{id}` and publishes the node's screen rect.
- The Rust `Canvas` component renders a native nsh text input as a **child of the gpu view**, positioned over that rect. Children draw over the renderer's frame (UP `website/modules/nsh.md:3762`, web-doc; gpu_view layer "under the children", macOS `gpu_view.rs:1-4`, verified). The input is styled with the node's font family, size and colour scaled by zoom.
- The renderer hides that node's glyphs while editing. Enter, Cmd+Enter or blur commits through `update_node{id, patch:{content}}` as one undo entry; Escape cancels.
- IME and caret come free from the native input. The text match is approximate in M0, and an exact match is not a goal.
- The inspector also has a content field, which is the fallback if the overlay misbehaves.
- Agents never need the overlay: they set `content` directly.

---

## 3. Drawing (wgpu 30)

### Compatibility (verified: scratch `cargo tree`, `cargo check`, registry index)
| crate | latest | wgpu dep | with wgpu 30 |
|---|---|---|---|
| vello | 0.12.1 | ^30 | ✅ single `wgpu v30.0.2` alongside `nsh-gpu =0.10.0` |
| vello_hybrid | 0.2.0 | ^29 | ❌ pulls 29.0.4 **and** 30.0.2 |
| vello_cpu | 0.5.0 | none | ✅ (CPU) |
| glyphon | 0.12.0 | ^30 (cosmic-text ^0.19, etagere ^0.3) | ✅ single wgpu |
| wgpu_text | 30.0.1 | ^30.0.1 | ✅ |
| wgpu_glyph | 0.28.0 | ^28 | ❌ |
| lyon_tessellation / cosmic-text 0.19 / swash 0.2.11 / parley 0.14 / etagere 0.3.1 / kurbo 0.13 / png 0.18.1 / tiny-skia 0.12 | — | none | ✅ |

- A combined scratch crate (glyphon, vello, vello_cpu, lyon, cosmic-text, parley, etagere, png, image, tiny-skia, nsh-gpu) resolved one `wgpu v30.0.2` and passed `cargo check`.
- My own probe (`/tmp/kyanbasu-council-scratch/probe`, nsh-gpu =0.10.0 + vello 0.12.1 + rmcp 3.16) also passed `cargo check`. It asserts `vello::Renderer: Send` and puts it inside a `GpuRenderer`.
- wgpu **31.0.1** is already published. Every wgpu-coupled crate will need to move in lockstep when nsh moves to it.

### Facts that decide the choice
- **nsh's target.** `frame.format()` is RGBA8 or BGRA8 *Unorm*, and colours must be sRGB-encoded and **premultiplied** (nsh-gpu `lib.rs:35-40`). Blending therefore happens in sRGB space, like CSS and Figma, which is what we want.
- **vello's target.** `render_to_texture` requires an `Rgba8Unorm` + `STORAGE_BINDING` target (REG/vello-0.12.1/src/lib.rs:462-482) and stores **un-premultiplied** colour (`vello_shaders-0.12.1/shader/fine.wgsl:1408-1410`). It also submits its own command buffer (`vello-0.12.1/src/wgpu_engine.rs:787`). So it needs an intermediate texture plus a premultiplying blit into nsh's target. Queue order keeps that correct.
- **vello's maturity.** Its README says it is "in an alpha state", with open items for **blur/filter effects, conflation artifacts, GPU memory allocation strategy, glyph caching** (`vello-0.12.1/README.md:46-54`). It offers only `draw_blurred_rounded_rect` as an analytic shadow (`scene.rs:244`).
- **glyphon.** It has a `ColorMode::Web` that stores sRGB in a linear texture to match browsers (`glyphon-0.12.0/src/text_atlas.rs:261-275`), so it is compatible with nsh's Unorm target. But it renders all its prepared text in one `render(pass)` call, so interleaving text in z-order with shapes needs several renderers or atlases.

### Options

**A. Own analytic renderer (recommended for M0).** Instanced SDF quads, plus an own glyph atlas, plus offscreen effect passes; lyon is added in M1 for free paths.
- **Mechanism.**
  - One instance stream in painter's order. Each instance has `kind` (rect/rrect/ellipse/glyph/image/shadow), world transform, size, per-corner radii, fill (solid, or a gradient index into a stops buffer), stroke (width, align, colour), opacity and clip index.
  - The fragment shader computes the analytic SDF coverage, giving exact AA at every zoom. Linear gradients are evaluated per fragment in sRGB.
  - Frame clipping uses a scissor rect when axis-aligned. Rotated clips use stencil or the SDF of the clip shape (M1).
  - Text: core shapes with cosmic-text, then swash rasterizes into an R8 atlas (etagere allocator) at `font_px × zoom × frame.scale()` quantized to buckets. During a pinch the nearest bucket is reused scaled, and glyphs are re-rasterized when the gesture ends.
  - Raster size is **capped at 256 px/em**. Above the cap, glyphs are drawn as scaled bitmaps, which is visibly soft only at extreme zoom; that is accepted for M0. M1 draws glyphs above the cap as outlines: swash or skrifa outlines, tessellated by lyon (or SDF/MSDF glyphs).
  - Colour emoji (RGBA atlas) are out of M0.
- **Drop shadow, by node kind.**
  - Rect/rrect/frame: **1 pass**, an analytic Gaussian emitted as a `shadow` instance just before its node in the same draw. The erf closed form is exact for axis-aligned rects; for rounded corners use the standard close approximation.
  - Ellipse/text, general case: **3 extra passes**. (1) Draw the node's coverage into an R8 mask at half resolution. (2–3) Separable Gaussian H then V. The result is then drawn as a tinted textured `shadow` instance in z-order. Masks are cached by `(node_rev, zoom bucket)`.
  - The general path is the M0 "shader-level effect". It proves the offscreen effect graph that later serves layer blur and background blur.
- **Strength.** Full control, minimal dependencies (no wgpu-coupled crates except nsh-gpu), deterministic, and very fast for the M0 primitive set. Effects are unrestricted.
- **Cost.** We own the shaders and the atlas. Arbitrary paths (pen tool, boolean results, dashes) need lyon tessellation with 4× MSAA into an intermediate texture and a resolve; that is M1.
- **Right when** the primitives are mostly analytic and effects matter more than arbitrary paths. That is M0.

**B. vello 0.12 for all content, plus own effect/overlay passes.**
- **Mechanism.** Encode per-node `vello::Scene` fragments, cached and `append`-ed with the camera `Affine` (`scene.rs:461`). Render to an Rgba8Unorm storage texture, then premultiply-blit. Effects are pre-rendered into textures and fed back via `register_texture`, which expects un-premultiplied Rgba8Unorm with `COPY_SRC` (`vello lib.rs:564-568`).
- **Strength.** A complete 2D imaging model now: paths, strokes and joins, dashes, gradients, clip layers, blend modes, text as outlines at any zoom.
- **Cost.** Alpha-state caveats as above, including GPU memory overflow under large scenes. Two extra copies per frame. Lock-step with wgpu majors. No blur, so shadows on non-rects still need our own passes. Compute-shader debugging is harder.
- **Right when** arbitrary vector paths and boolean ops become core (M2+) and vello's memory story has settled. Re-evaluate then behind the same `Raster` seam.

**C. CPU raster (tiny-skia / vello_cpu) then texture upload.**
- **Strength.** Deterministic and simple.
- **Cost.** Uploading a 4096² texture at 60 fps during pan/zoom is not viable.
- **Right as** a reference oracle in tests only.

**Recommendation: A**, with a `trait Raster` seam inside `kyanbasu-render` so vello can replace the path/text layer later. One draw function serves the view, export and tests (§4, §6).

**Colour/alpha contract.**
- Shaders output premultiplied sRGB and blend with `One, OneMinusSrcAlpha`.
- Clear the target first (`lib.rs:335`).
- Rebuild pipelines if `frame.format()` changes (RGBA vs BGRA; `lib.rs:36-38`).

---

## 4. Agent surface

Verified building blocks:
- **rmcp 3.16.0.** It has `server`, `transport-io` (stdio), `transport-async-rw` and `transport-streamable-http-server` (REG/rmcp-3.16.0/Cargo.toml:130-197).
- **Any byte stream is a transport.** Any `S: AsyncRead + AsyncWrite + Send + 'static` becomes an MCP transport (`src/transport/async_rw.rs:39-49`). My probe compiled `H.serve(tokio::net::UnixStream)`, `H.serve(stdio())` and `StreamableHttpService::new(..)`.
- **No precedent in ~/Develop.** No existing app has MCP or an in-app agent server (grep by the conventions agent).
- **Stranger's CLI pattern (verified).**
  - `#[native_module("stranger-native")] fn native(..) { if cli::is_cli_invocation() { std::process::exit(cli::run_from_env()); } … }` (`~/Develop/stranger/ext/stranger-native/src/lib.rs:28-34`).
  - `is_cli_invocation` checks for a lowercase argv0 or `--cli` as the first argument (`cli.rs:25-37`).
  - It runs before AppKit because the generated host's `main()` builds the UI sets, calling each crate's `__nsh_native_module()`, *before* `nsh_macos_app::main()` (`~/Develop/stranger/.nsh/rust/macos-app/main.rs:3-8, 37-40`).
  - **Fallback** if a later nsh changes that ordering: a separate `[[bin]]` shim (stranger already declares `src/bin/stranger.rs`, `ext/stranger-native/Cargo.toml:16`), copied into `Contents/MacOS` or `Contents/Resources` by an `apple-ship.toml` `pre_build` hook or packaging script (tensamo precedent: `scripts/package-macos.sh:11-30`, conventions agent).
- **Tensamo's in-app server.** A tokio runtime in a `OnceLock` (`~/Develop/tensamo/ext/tensamo-native/src/supervisor.rs:169-184`) runs a loopback server.
- **No socket entitlement needed.** Developer-ID apps here are not sandboxed (`packaging/developer-id.entitlements` in tensamo/omnia/biblio). A sandboxed build would need `com.apple.security.network.server` (`~/Develop/stranger/nsh.json:25-27`).
- **Port conflict.** `nsh run` serves on port 8790 and up (stranger skill `references/tooling.md:81`).

### Options
| | Mechanism | Strength | Cost | Right when |
|---|---|---|---|---|
| **1. Streamable HTTP on 127.0.0.1** | `StreamableHttpService` behind hyper/axum in-app | One URL; no shim | Not every client speaks it; needs a token, Origin and DNS-rebinding defence; port management | A client set that is HTTP-only |
| **2. Unix-socket MCP in-app + stdio shim** (recommended) | The app runs rmcp per accepted `UnixStream` at `~/Library/Application Support/<bundle-id>/agent.sock` (dir 0700, socket 0600). `Kyanbasu --mcp` is the same binary in stranger-style CLI mode: a byte pipe stdin/stdout ↔ socket, because both sides are newline-delimited JSON-RPC. It runs `open -b <id>` and waits for the socket if the app is not running. | Works with every stdio MCP client (Claude Code `claude mcp add kyanbasu -- …/Kyanbasu --mcp`, Codex, T3); filesystem-permission auth; unreachable from browsers; no ports | A tiny shim mode; app-launch race handled by a wait-for-socket with timeout | Default |
| **3. CLI only** | `Kyanbasu --cli call <tool> <json>` | Scriptable | Not interactive for agents; no session | Plus-one for CI scripts |

**Recommendation: 2.** Add `--cli call/snapshot` (3) on the same socket for scripts and E2E tests. Option 1 is a later opt-in toggle that mounts the same `ServerHandler` in `StreamableHttpService`.

**Threading.**
- The agent thread is a `std::thread` with its own tokio runtime held in a `OnceLock`, started idempotently from `Kyanbasu.start(cx)` (TSX hot reload re-runs module code: `mixed.md:404`).
- Tool handlers call `session.dispatch(Origin::Agent{client}, cmds)` directly, because the Session is `Send` and its mutex is held only briefly.
- Reads come from `session.snapshot()` and never touch the engine thread.

**MCP tools (M0).**
- **`get_document {depth?, fields?}`** returns the tree with ids, kinds, names, props and computed world bounds.
- **`query_nodes {ids?, name_glob?, kind?, text_contains?, within?, intersects_rect?, limit}`** returns node summaries.
- **`get_node {id}`** returns full props plus world bounds plus text layout metrics.
- **`dispatch {commands: Command[], label?}`** is atomic and returns `{seq, created: {temp_id → id}, changed_ids, error?}`. This is the batch tool; schemas come from `schemars` on the shared `Command` enum.
- **`undo` / `redo`** return `{seq, label}`.
- **`get_editor_state`** returns selection, tool, camera (`x, y, zoom`), viewport size in points, `can_undo`/`can_redo` and the current gesture.
- **`get_changes {since_seq}`** returns event-log entries `{seq, origin, label, changed_ids}`. This polling is the observation contract.
- **`export_png {node_id? | rect?, scale=1|2, background?, path?}`** returns MCP image content (base64 PNG) plus `{width, height}`, and writes to `path` if given.
- **`hit_test {x, y, space: "world"|"view"}`** and **`simulate_input {events: InputEvent[]}`** drive the same tool machine as the mouse. They make UI-level E2E testable.
- **Change notifications.** MCP resource `kyanbasu://document` with `notifications/resources/updated` is optional (M1), because client support varies. Polling `get_changes` is the guaranteed path.

**Snapshot rendering.**
- `export_png` uses an **offscreen renderer on its own lazily created device** (wgpu Instance → adapter → device via pollster) on the agent thread.
- It must not go through the view, because views out of sight render nothing (macOS `gpu_view.rs:13-17`) and the view may be capped by `MAX_SIDE`.
- Steps:
  1. Render the snapshot into an `Rgba8Unorm` texture with `RENDER_ATTACHMENT | COPY_SRC`, using the same `SceneRenderer::draw`.
  2. `copy_texture_to_buffer` with rows padded to 256 bytes (`wgpu-types-30.0.2/src/lib.rs:116`).
  3. `map_async`, then `device.poll` (`wgpu-30.0.2/src/api/buffer.rs:392`, `device.rs:95`).
  4. Un-premultiply and encode with `png` 0.18 (already in nsh's dependency tree).
- Alternative: clone the view's device (`wgpu::Device: Clone`, `wgpu-30.0.2/src/api/device.rs:19`). That only works while a view is mounted, so the private device wins.

---

## 5. Document model, actions and TSX subscriptions

**Model (kyanbasu-core, no nsh, no wgpu).**

```text
Document { format: "kyanbasu", version: 1, id, name, next_id: u64, root: NodeId /* page frame */, nodes }
Node { id: NodeId("n42"), name, parent, children: Vec<NodeId>, kind, rev: u64,
       x, y, rotation, width, height,                // f64, parent-relative
       corner_radius: [f32;4], opacity, visible, locked,
       fills: Vec<Paint>, strokes: Vec<Stroke{paint, width, align: Inside|Center|Outside}>,
       effects: Vec<Effect> }
NodeKind = Frame{clip_content} | Rectangle | Ellipse | Text{content, font_family, font_size, font_weight, line_height, letter_spacing, align, auto_resize}
Paint = Solid{color:"#rrggbbaa"} | LinearGradient{from:(f32,f32), to:(f32,f32) /*node-relative 0..1*/, stops:[{offset, color}]}
Effect = DropShadow{color, offset_x, offset_y, blur, spread, visible}
```

- **IDs.** Stable, short and doc-unique (`n` + counter persisted in `next_id`). They are never reused, which makes them agent-friendly. In a batch, `CreateNode{temp_id:"$card"}` can be referenced by later commands as `"$card"`. The result maps temp ids to real ids.
- **Text layout belongs to the core.** cosmic-text produces glyph runs, line metrics and bounds. Text bounds feed hit-testing, `auto_resize` and agent queries, and the renderer consumes the same glyph runs. Bundle one default font (e.g. Inter) for deterministic layout, plus system fonts via fontdb. Whether cosmic-text's `FontSystem` is `Send`/`Sync` is **unverified** and must be checked in the first spike. If it is not, keep it inside `Mutex<Editor>`.

**One `Command` enum** (`#[derive(Serialize, Deserialize, JsonSchema)] #[serde(tag="type", rename_all="snake_case")]`) shared by the UI, input tools and the agent:
- **Document commands:** `create_node`, `delete_nodes`, `update_node{id, patch}` (`patch` is a typed `NodePatch` of optional fields), `move_nodes{ids, parent, index}`, `reorder`, `duplicate_nodes`, `set_document{name}`.
- **Editor commands:** `set_selection{ids, mode: replace|add|toggle}`, `set_hover{id?}`, `set_layer_expanded{ids, expanded}`, `begin_text_edit{id}` / `end_text_edit{commit}`, `set_tool`, `set_camera{x, y, zoom}`, `zoom_to_fit{ids?}`, `undo`, `redo`, `new_document`, `open{path}`, `save{path?}`. Every piece of editor UI state shown anywhere, layer expansion included, has a command, so agents can operate all of it.
- **Input commands:** `input{event: InputEvent}`, which goes through the tool machine.

**Lowering, transactions and undo.**
- `Editor::dispatch(origin, Vec<Command>)` validates, then lowers each document command to primitive `Op`s, each carrying its inverse. The ops are `InsertSubtree{snapshot, parent, index}`, `RemoveSubtree{…}`, `SetFields{id, before: NodePatch, after: NodePatch}` and `Move{id, from: (parent, index), to: (parent, index)}`.
- **Batches are atomic.** On the first error the ops already applied are inverted in reverse, and the error names the command index.
- **One undo entry** per batch: `{label, origin, ops}`. Undo applies the inverses in reverse.
- **Editor commands are not undoable**, matching Figma: selection and camera stay out of history.
- **Gestures.** A drag, resize or create calls `begin_gesture()`. Live ops are applied and published every move, but not pushed to the undo stack. `commit_gesture(label)` collapses them into one undo entry with net before/after per field. `cancel_gesture()` (Escape) reverts.
- **Event log.** `seq` is monotonic. Each entry `{seq, origin: Ui|Input|Agent{client}, label, commands, changed_ids}` is kept in a ring buffer, and `snapshot.rev = seq`.
- **Errors** are typed (`NotFound{id}`, `Locked{id}`, `InvalidParent`, `Validation{path, msg}`) so agents can self-correct.

**File format.**
- Pretty JSON with a nested tree: `{"format":"kyanbasu","version":1,"document":{…,"children":[…]}}`, saved as `.kyan`. It is diffable and agent-readable.
- Fields are written in a deterministic order.
- Undo history is not saved.
- A loader with a `version` gate makes migrations explicit.

**TSX subscriptions.** Rust owns everything; TSX holds read-only accessors (stranger skill `references/mixed.md:83-131`).
- **Write path.** `Kyanbasu.dispatch(commands: JsonValue) -> Result<JsonValue, String>` is a synchronous call, so it runs inside the JS call and returns at once (`mixed.md:276-279`). Sync functions must not touch signals (`mixed.md:291`), so dispatch only mutates the Session.
- **Notification bridge.** The Session keeps a subscriber list, `Mutex<Vec<UnboundedSender<Changed>>>`, and each commit fans `Changed{seq, kinds}` out to it, pruning closed senders.
  - Each `Kyanbasu.subscribe(cx)` call (made from `start`) creates a **new** `tokio::sync::mpsc::unbounded_channel` and an nsh `spawn` that drains it on the engine thread. That task belongs to the caller's owner, so a TSX hot reload that re-runs module code drops the old task and creates a fresh subscription. Nothing is single-consumer.
  - The drain-a-tokio-channel-in-`spawn` pattern is the biblio precedent, verified at `~/Develop/biblio/crates/biblio-ui/src/runtime.rs:143-158`.
  - Only the agent server thread is `OnceLock`-guarded, because it is process-wide.
- **Granular signals.** The drain task updates separate `global::<T>()` signals (REG/nsh-core-0.10.0/src/element/ambient.rs:671-684; `global` is per surface): `LayerRows` (flattened, keyed rows: id, name, kind, depth, visible, locked, expanded, has_children), `Selection`, `Inspector` (props of the selection, with mixed values marked), `History` (`can_undo`, `can_redo`, labels), `ToolState` and `DocMeta`.
- **Exposure to TSX.** Each signal is returned by a `cx` function (`Kyanbasu.layers(cx) -> Signal<LayerRows>`), which TSX sees as `Promise<Accessor<T>>` (`mixed.md:101-131`). TSX gets each accessor once, at module level.
- **Avoid needless updates.** `global()` signals use `SignalEquals::Never` (`ambient.rs:683`), so the bridge compares before `set`. A move-drag must not rebuild `LayerRows`; it updates only `Inspector`.
- **Layers panel.** Use the virtualized `List` keyed by node id (SKILL.md non-negotiables). At 10k nodes a full `LayerRows` crosses as about 1 MB of JSON per structural change. That is acceptable for M0; a windowed row API comes later.

---

## 6. Testing

**1. Core unit and property tests** (`cargo test -p kyanbasu-core`, no GPU, no nsh):
- every Command round-trips through serde
- batch atomicity: a failing command k leaves the document byte-identical
- undo/redo inverse law: apply, undo, compare equal to the original (proptest over random command sequences)
- a gesture coalesces into one undo entry
- temp-id resolution
- hit-test (rotation, rounded corners, ellipse, z-order, locked or hidden nodes)
- tool state machine driven by synthetic `InputEvent`s (drag-move, resize with Shift aspect lock, marquee, create rect)
- camera math (zoom about a point)
- file save → load → equal
- text layout bounds with the bundled font

**2. Offscreen GPU render tests** (`cargo test -p kyanbasu-render`):
- Open a device with pollster. If there is no adapter, return early, as nsh's own tests do (`// No GPU here.`, REG/nsh-engine-0.10.0/src/gpu.rs:1221).
- Two levels:
  - `SceneRenderer::draw` into a texture.
  - The real `CanvasRenderer` through the public `GpuContext::new` (`nsh-gpu lib.rs:158`) plus `GpuFrame::new(GpuFrameParts::new(..))` (`lib.rs:245-273`), calling `prepare`, then `render`, then submit, then read back. This exercises exactly the code nsh runs.
- **Assertions** are probe-based, not byte-exact goldens:
  - pixel colour at shape centres (premultiplied sRGB)
  - AA edge coverage within a tolerance
  - gradient endpoints
  - shadow offset centroid and falloff monotonicity
  - text ink bounding box versus core layout bounds (bundled font)
  - BGRA and RGBA formats both
  - scale 1, 2 and 1.6 (the MAX_SIDE case)
- Optional: diff against a tiny-skia CPU render of the same scene with a tolerance as a reference oracle.

**3. nsh layer.**
- `App.test.tsx` under `nsh test` (headless, which draws nothing: `rust-testing.md:238-245`). Press a toolbar tool, then dispatch via `Kyanbasu.dispatch` and check that the layers panel and inspector update: `waitFor("Rectangle 1")`, edit an inspector field, then check `get_node`. Press each Select/Menu the feature adds (SKILL.md non-negotiables).
- `nsh test --target macos` for a real-window screenshot (`app.screenshot`), for visual sign-off only.

**4. Agent E2E** (`cargo test -p kyanbasu-agent`):
- Start a `Session` plus an rmcp server on a temporary Unix socket in-process. Connect an rmcp client (`client` feature) over `UnixStream`.
- Script: `tools/list`; `dispatch` a batch that creates a frame, rect and text with temp ids; `query_nodes`; `undo` and check the change is gone; `redo`; `export_png` and decode the PNG, then probe pixels; `get_changes` and check seq order.
- A second test spawns the built binary in `--mcp` shim mode against a running test session. This is M0-late, because it needs the bundled binary.
- Manual acceptance: `claude mcp add kyanbasu -- <app>/Contents/MacOS/Kyanbasu --mcp`, then ask Claude Code to build a card. The agent's result must show in the live canvas, layers panel and undo stack.

---

## Recommended architecture: layout

```
kyanbasu/
  nsh.json            # "nsh": ">=0.10, <0.11" (omnia precedent: ~/Develop/omnia/nsh.json:6); dependencies: {"kyanbasu-native": {"path": "ext/kyanbasu-native"}}
  apple-ship.toml     # apple-ship dev / deploy --platform macos / ship --platform macos --channel developer-id
  packaging/developer-id.entitlements
  App.tsx  App.test.tsx  src/ui/ (styled controls)  src/panels/{Toolbar,Layers,Inspector}.tsx  src/store/editor.ts (accessors, once)
  crates/
    kyanbasu-core/    # model, ids, Command/Op/undo/log, Session (Mutex<Editor> + ArcSwap<RenderSnapshot> + wakers + change tx),
                      # tools/input state machine, hit-test, camera, text layout (cosmic-text), file format, schemars
    kyanbasu-render/  # depends on `wgpu = "30"` directly (same major as nsh-gpu, so Cargo unifies it to ONE wgpu, as the scratch
                      # tree showed) and on no nsh crate: SceneRenderer (SDF instances, glyph atlas via swash+etagere, gradients,
                      # effect passes), Offscreen (device via pollster, render→PNG). The ext crate holds a compile-time check that
                      # `nsh_gpu::wgpu::Device` and `wgpu::Device` are the same type (a fn taking one, called with the other)
    kyanbasu-agent/   # rmcp ServerHandler (tools above), unix-socket listener, stdio shim, CLI call
  ext/kyanbasu-native/  # nshm: #[native_module("kyanbasu-native")]: Canvas #[component] (gpu_view + Rust input handlers),
                        # CanvasRenderer: GpuRenderer (wraps SceneRenderer, catch_unwind), Kyanbasu #[module]
                        # (start(cx), dispatch, signal accessors), --mcp / --cli switch before AppKit (stranger pattern)
```

- Path dependencies from the ext crate to `../../crates/*` are **unverified** under nsh's generated host workspace. The host references the ext crate by absolute path (`~/Develop/omnia/.nsh/rust/macos-app/Cargo.toml:15`); none of the ext crates I found in ~/Develop uses such path deps.
- M0 step 1 must prove `nsh check` and `nsh build` with them. Fallback: put the crates as modules inside the ext crate.
- `nsh-core = "0.10.0"` caret in the ext crate (omnia/tensamo style). Never `=`, never bump without asking.

## M0 scope (accepted, with ordering)
1. **Spike, 2–3 days (gate).**
   - `nsh init --template mixed`, then `nsh check`/`nsh test` green (SKILL.md "First app").
   - The ext crate with path deps builds.
   - A Rust `Canvas` component with `gpu_view().renderer(..)` clears to a colour.
   - Log wheel, pinch, touch and key events in Rust handlers.
   - `apple-ship dev` runs it.
   - An offscreen test renders one SDF rect and reads it back.
2. **Core.** Model, commands, undo/gestures, log, file I/O, hit-test, tool machine, camera; text layout with the bundled font.
3. **Render.** Rect/ellipse/frame (clip with scissor), corner radius, solid and linear-gradient fills, stroke (inside/center/outside), opacity, text via atlas, selection/hover/handles/marquee overlay, drop shadow (analytic for rrect; mask + separable blur for ellipse and text).
4. **Shell (TSX).** Toolbar (V/R/O/T/F/H tools), layers panel (virtualized, select, rename, visibility, lock, reorder by buttons), inspector (x, y, w, h, rotation, radius, fill solid/gradient, stroke, opacity, shadow, text props), Cmd+Z/Shift+Cmd+Z, Cmd+S/Cmd+O via `nsh/desktop` menus.
5. **Agent.** Socket server, `--mcp` shim, tools `get_document`, `query_nodes`, `get_node`, `dispatch`, `undo`/`redo`, `get_editor_state`, `get_changes`, `export_png`, `hit_test`, `simulate_input`.
6. **Ship.** `apple-ship deploy --platform macos` (the default platform is iOS, so pass it explicitly).

Out of M0: pen/path tool (lyon), boolean ops, components/instances, auto layout, multiple pages, images, layer blur, multi-window, collaborative or CRDT editing, HTTP transport.

## Key risks and mitigations
1. **Renderer panic kills every GPU view on the surface** (no `catch_unwind` around `render`, `gpu.rs:1094`). Mitigation: `catch_unwind` in `CanvasRenderer::render`, draw an error frame and log; keep the core panic-free (`Result` everywhere).
2. **The 4096-px frame cap** lowers sharpness on large windows on 5K/6K displays (`gpu.rs:635-648`). Mitigation: always map with `frame.scale()`. Accept it for M0, or tile the canvas into ≤4096 views later. Track it as a possible upstream nsh issue.
3. **Input path details unverified at runtime.** The trace exists only in code (no test fires mouse events on a gpuView). Mitigation: spike step 1 logs every event type on the real macOS host. Fallback is TSX handlers calling `Kyanbasu.input`.
4. **Text: cosmic-text `FontSystem` thread-safety and font determinism.** Mitigation: hold it inside `Editor`, bundle a font for tests, and re-rasterize the atlas by zoom bucket with gesture-end refinement.
5. **wgpu major drift.** wgpu 31 is out; nsh-gpu pins 30 (re-exported as `nsh_gpu::wgpu`, `lib.rs:57`). Mitigations:
   - `kyanbasu-render` declares `wgpu = "30"`, and the ext crate's type-equality check fails the build if the two ever diverge.
   - Avoid wgpu-coupled third-party crates in M0; strategy A needs none.
   - Bump wgpu only together with an nsh upgrade, and never bump nsh without asking (project rule).
6. **Signal churn and large layer trees across the JS bridge.** Mitigation: granular signals, compare before set, a virtualized List, and a windowed rows API later.
7. **Agent server lifecycle.** Hot reload re-runs `start`; a stale socket file; app not running. Mitigation:
   - a `OnceLock` guard on the server thread only, with per-call re-creatable change subscriptions (§5);
   - unlink and rebind the socket after a pid check;
   - the shim launches the app and waits with a timeout.
8. **Security.** Mitigation: Unix socket in a user-only 0700 directory, no TCP by default; any future HTTP transport needs a bearer token plus an Origin check on 127.0.0.1, outside 8790+.
9. **Mutex contention between gesture writes and agent batches.** Mitigation: short critical sections and snapshot reads for agents. A batch that arrives mid-gesture is queued until `commit_gesture`, or applied with the gesture rebased; pick queueing for M0.
10. **Unverified items.**
    - ext path dependencies under the nsh host build;
    - parley/peniko font-type interop (only relevant if option B is adopted);
    - whether `keymap`/`Menu` APIs in 0.10 match UP web docs (verify in `.nsh/types`);
    - responder capture outside the window;
    - that native input children positioned over a gpuView receive focus and IME correctly (text-edit overlay);
    - wheel/pinch coalescing on the engine side;
    - how macOS GitHub runners expose a GPU (render tests must skip gracefully).

## Evidence artefacts
- `/tmp/kyanbasu-council-scratch/probe` (nsh-gpu 0.10 + vello 0.12.1 + rmcp 3.16: `cargo check` → `Finished dev profile … in 24.54s`)
- `/tmp/kyanbasu-compat-scratch/*` (per-crate `cargo tree` single-wgpu checks; raw index JSON in `idx/`).
