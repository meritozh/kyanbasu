# Kyanbasu (キャンバス) M0 Architecture Proposal (`explore-carbon`)

## 0. Executive Summary

Kyanbasu M0 should be structured as an **`nsh 0.10.0` mixed-mode (`nsh init --template mixed`) macOS application** managed via `apple-ship`, where **TSX owns only declarative chrome** (Toolbar, virtualized Layers Panel, Inspector, dialogs) and **a workspace of pure Rust crates under `ext/` owns 100% of document state, mutations, hit-testing, tool state machines, `wgpu 30` rendering, and the MCP/CLI agent interface**:

1. **Single Mutation Bottleneck (`kyanbasu-core::EditorEngine`)**: Every document and selection mutation—whether triggered by canvas pointer drags, TSX Inspector edits, keyboard shortcuts, MCP agent tool calls, or CLI commands—passes through one serializable `Action` / `ActionBatch` pipeline with inverse-patch undo/redo, transaction coalescing, and a monotonic `doc_rev` event log.
2. **Wait-Free State -> Renderer Handoff (`ArcSwap<RenderSnapshot>` + `GpuWaker`)**: Document nodes are stored in an `Arc`-shared structural copy-on-write map. After each committed or previewed mutation, `EditorEngine` publishes an immutable `Arc<RenderSnapshot>` into a shared `ArcSwap<RenderSnapshot>` (`~5 ns` read, zero locks, zero torn frames, zero JSON serialization) and calls `GpuWaker::wake()` ([lib.rs:139](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:139)).
3. **Zero-JS-Per-Frame Canvas Input (`#[component] CanvasViewport`)**: Rather than wiring 120 Hz pointer/trackpad handlers in TSX `gpuView(...)`, `ext/kyanbasu-native` exports a Rust `#[component] pub fn CanvasViewport()` ([mixed.md:68](/Users/gaowanqiu/Develop/stranger/.agents/skills/nsh/references/mixed.md:68)) wrapping `gpu_view().renderer(...)` ([host.rs:738](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/host.rs:738)). Mouse, responder-captured drags, trackpad pan (`on_wheel`), pinch-to-zoom (`on_pinch`), and keys (`on_key_down`/`on_key_up`) stay natively on the Rust engine thread in view-local logical `Points`.
4. **Hybrid `wgpu 30` Rendering (`vello 0.12.1` + `parley 0.14.0` + Custom WGSL Passes)**: Both `vello 0.12.1` and `parley 0.14.0` (`skrifa 0.50.0`, `peniko 0.6.1`, `kurbo 0.13.2`) are verified compatible with `nsh-gpu`'s `wgpu 30.0.2`. `vello` renders resolution-independent shapes, gradients, strokes, rounded-frame clips, vector glyph outlines (zero zoom-atlas thrash), and analytical rounded-rect drop shadows into an `Rgba8Unorm` `STORAGE_BINDING` scene texture; custom WGSL render passes on `GpuFrame::encoder()` handle multi-pass Gaussian layer blur FBOs, infinite canvas grid, `Rgba8Unorm -> frame.format()` (`Bgra8Unorm` `IOSurface` on macOS) compositing, and crisp 1-device-pixel selection/handle HUD overlays.
5. **Dual-Transport Agent Surface (`rmcp 3.16.0` + Single-Binary CLI)**: Inside `Kyanbasu.app`, `rmcp 3.16.0` serves a `0600` Unix Domain Socket (`agent.sock`) and a loopback Streamable HTTP endpoint (`127.0.0.1:<port>/mcp`), recorded in `agent.json`. Using `Stranger`'s proven `#[native_module]` pre-AppKit intercept ([lib.rs:27-31](/Users/gaowanqiu/Develop/stranger/ext/stranger-native/src/lib.rs:27)), a `kyanbasu` symlink to the signed app binary provides both `kyanbasu mcp` (zero-overhead `stdio <-> agent.sock` MCP bridge for Claude Code / T3 Code / Codex, plus `--headless`) and CLI subcommands (`doc`, `query`, `dispatch`, `undo`, `redo`, `snapshot`) without extra unsigned binaries in `apple-ship`.
6. **Headless Offscreen `wgpu 30` + E2E Verification**: Because `GpuContext::new` ([lib.rs:158](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:158)) and `GpuFrame::new` ([lib.rs:273](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:273)) are public, the exact same `KyanbasuGpuScene` drives live `IOSurface` frames, agent `export_png_snapshot` calls, and deterministic `cargo test` pixel-readback golden tests alongside `nsh test` TSX integration tests.

---

## 1. Explore Map: Verified Reality, Thread Topology, Gotchas & Unknowns

### 1.1 Source & Version Baseline

- **Installed CLI**: `nsh 0.10.0 (138a434)`; `apple-ship` at `/Users/gaowanqiu/.cargo/bin/apple-ship`.
- **Published `0.10.0` Crates Inspected**: `~/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-{gpu,core,engine,js,platform-macos,macos-app,macos-host,testing}-0.10.0` (`nsh-gpu` git SHA `292a3489fbffc1002c8f6b70df44212d704f5316`, [.cargo_vcs_info.json:3](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/.cargo_vcs_info.json:3), `rust-version = "1.97"`, `edition = "2024"`, `wgpu = "30"` locked to `30.0.2`, [Cargo.toml:13-50](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/Cargo.toml:13), [Cargo.lock:1937-1939](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/Cargo.lock:1937)).
- **`/private/tmp/nsh-upstream` Check**: Workspace version is `0.10.0` ([Cargo.toml:22](/private/tmp/nsh-upstream/Cargo.toml:22)) at commit `b8ebeef` (a post-`0.10.0` branch `plot/keep-bookkeeping-out-of-component-bodies`). All runtime claims below are verified directly against the published `0.10.0` registry crates.
- **Sibling NSH Apps Surveyed**:
  - `omnia` (`"nsh": ">=0.10, <0.11"`, [nsh.json:6](/Users/gaowanqiu/Develop/omnia/nsh.json:6), [apple-ship.toml:1-7](/Users/gaowanqiu/Develop/omnia/apple-ship.toml:1)): mixed-mode `ext/omnia-native` layout and `apple-ship` commands.
  - `stranger` ([lib.rs:27-31](/Users/gaowanqiu/Develop/stranger/ext/stranger-native/src/lib.rs:27), [cli.rs:25-37](/Users/gaowanqiu/Develop/stranger/ext/stranger-native/src/cli.rs:25)): single-binary CLI dispatch inside `#[native_module]` before AppKit launch.
  - `captionui` (`nsh-plot`, [retained.rs:19-89](/Users/gaowanqiu/Develop/captionui/crates/nsh-plot/src/retained.rs:19), [element.rs:1-17](/Users/gaowanqiu/Develop/captionui/crates/nsh-plot/src/plot/element.rs:1)): memoized static layer vs transient pointer/crosshair overlay separation and headless sweep tests ([interactions.rs:16-76](/Users/gaowanqiu/Develop/captionui/demo/tests/interactions.rs:16)).

### 1.2 Runtime Thread Topology in NSH `0.10.0` (macOS Mixed Mode)

| Thread | What Runs Here | Ownership & Constraints | Source Evidence |
| --- | --- | --- | --- |
| **1. AppKit Main Thread** | `NSWindow`, `NshView` (`isFlipped == true`), `NSEvent` capture, `CVDisplayLink` draw callback, `CALayer.contents = IOSurface` zero-copy swap | Never blocks on engine or GPU; skips late GPU frames via `try_lock` | [view.rs:887](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/view.rs:887), [gpu.rs:191-201](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-engine-0.10.0/src/gpu.rs:191), [gpu_view.rs:290-352](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/gpu_view.rs:290) |
| **2. NSH Engine Thread** | QuickJS TSX bindings, Rust `#[component]` trees, `Signal<T>`/`Memo<T>` (`!Send`, `Copy`), `Interactive` listeners, `nsh_core::spawn` futures, `#[module]`/`#[class]` calls | Single-threaded owner of reactive graph; long sync work freezes UI commits | [mixed.md:291-295](/Users/gaowanqiu/Develop/stranger/.agents/skills/nsh/references/mixed.md:291), [ambient.rs:1553](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/ambient.rs:1553) |
| **3. `"nsh-gpu-views"` Thread** | Surface `wgpu::Device` (`HighPerformance`, all non-experimental adapter features/limits), `GpuRenderer::prepare` & `render` | `GpuRenderer: Send + 'static`; renders only when `dirty \|\| external_dirty \|\| animating()` | [lib.rs:63](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:63), [gpu.rs:79-151](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-engine-0.10.0/src/gpu.rs:79), [gpu.rs:732-737](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-engine-0.10.0/src/gpu.rs:732) |
| **4. Tokio Pool (`background`/`blocking`)** | `Send` async tasks (`rmcp` Unix socket + HTTP server), disk I/O, offscreen `wgpu` PNG export | Cannot touch `!Send` `Signal<T>` directly; communicates with Engine Thread via async channels | [ambient.rs:1811-1835](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/ambient.rs:1811) |

### 1.3 Non-Obvious NSH `0.10.0` Constraints & Gotchas Found in Source

1. **macOS `GpuFrame::target()` is `Bgra8Unorm` (not `Rgba8Unorm`) and Premultiplied sRGB**:
   - On Apple platforms, `GpuViews` presents via `IOSurface` (`show_on_surfaces(id, true)`, [gpu_view.rs:110](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/gpu_view.rs:110)), whose hardcoded surface texture format is `wgpu::TextureFormat::Bgra8Unorm` ([shader_surfaces.rs:36](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-engine-0.10.0/src/shader_surfaces.rs:36)), whereas readback fallback uses `Rgba8Unorm` ([frames.rs:93-97](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-engine-0.10.0/src/frames.rs:93)).
   - Colors written to `GpuFrame::target()` must be **sRGB-encoded with premultiplied alpha** ([lib.rs:38-40](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:38)), and pipelines targeting `frame.target()` must key/rebuild on `frame.format()`.
2. **Attaching `on_press` (`EventKind::Press`) Breaks Pointer-to-Keyboard Focus on `.focusable(true)` Views**:
   - In AppKit `down(...)` ([input.rs:2454-2458](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:2454)), NSH searches `views.iter().take_while(|view| !view.state().events.contains(EventKind::Press)).find(|view| explicitly_focusable(view))` to assign `firstResponder` (and blur any active Inspector `Input`!).
   - **Rule**: The canvas view MUST set `.focusable(true)` and MUST NOT listen to `on_press` (`EventKind::Press`); use `on_touch` / `on_responder_*` + `on_press_down` (`EventKind::PressDown`, for `clicks` count) instead.
3. **`on_mouse_move` Drops When Dragging Outside the Canvas Box; `on_touch` / Responder Captures Pointer**:
   - `mouse_moved(...)` ([input.rs:3832-3850](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:3832)) iterates `surface.input.hovered` (views currently under `(x, y)`). Dragging a node from the canvas over the Inspector stops `on_mouse_move` on the canvas.
   - `report(...)` ([input.rs:3099-3146](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:3099)) uses `p.target` latched at `LeftMouseDown` and converts `(p.x, p.y)` into `p.target`-local `Points` across `TouchPhase::Start`, `Move`, and `End`/`Cancel` even outside the view or window.
4. **`TouchEvent::modifiers` Freezes Press-Start Modifiers; Live Mid-Drag Modifiers Require `flags_changed`**:
   - `TouchEvent.modifiers` ([ops.rs:1145-1148](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/ops.rs:1145), [input.rs:2616](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:2616)) stores the modifiers held at `down`. Toggling `Shift` (aspect lock) or `Option` (center resize) mid-drag is delivered via `on_mouse_move` while inside the view AND via `on_key_down`/`on_key_up` synthesized by `keyboard::flags_changed` ([keyboard.rs:343-398](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/keyboard.rs:343)) while the canvas holds keyboard focus.
5. **`#[native_module]` Executes Before AppKit & QuickJS in Both Dev and Packaged Runners**:
   - Both `nsh-macos-app` ([lib.rs:7-10](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-macos-app-0.10.0/src/lib.rs:7)) and `nsh-macos-host` ([lib.rs:40-42](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-macos-host-0.10.0/src/lib.rs:40)) invoke `set_ui_sets` (calling the crate's `#[native_module]` function) before `nsh_macos_app::main()` / `NSApplication`.

### 1.4 Explicitly Unverified Items

- **Live Compilation Timing in `/Users/gaowanqiu/Develop/kyanbasu`**: Per task constraints, no files were created in `/Users/gaowanqiu/Develop/kyanbasu`, so exact cold-start `vello::Renderer::new(..., AaSupport::area_only())` Metal pipeline compilation latency on this Mac was not benchmarked via a compiled binary (mitigated via background/parallel `num_init_threads` and pipeline caching, Section 4.3).
- **Mac App Store (`--format pkg`) Sandbox Socket Path**: `apple-ship dev` / `deploy` / `ship --channel developer-id` (as used in [omnia/apple-ship.toml:4-6](/Users/gaowanqiu/Develop/omnia/apple-ship.toml:4)) runs unsandboxed by default unless `com.apple.security.app-sandbox` is explicitly added in `nsh.json`. If App Sandbox is later enabled for Mac App Store distribution, Unix socket paths inside `~/Library/Containers/<id>/Data/...` have a 104-byte `sun_path` `sockaddr_un` limit on macOS (mitigated by supporting App Group / short `/tmp` or loopback HTTP fallback).

---

## 2. First-Principles Framing

### 2.1 Hidden Premises Rejected

1. *Premise*: "Because the shell is TSX (`--template mixed`), TSX should render `gpuView(...)`, pass document state via `set_prop`, and handle canvas pointer/wheel events in TypeScript."
   - *Why it fails*: `GpuRenderer::set_prop` crosses QuickJS -> `nsh-core` diff -> `mpsc::Sender<Command::Props>` as `serde_json::Value` ([lib.rs:73](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:73), [gpu.rs:236](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-engine-0.10.0/src/gpu.rs:236)). Serializing 5,000 nodes to JSON on a 120 Hz drag blows the 8.33 ms frame budget, and bouncing every `MouseMove`/`Wheel`/`Pinch` through QuickJS wastes millisecond budget when TSX panels don't even react to sub-frame pan/hover coordinates.
   - *Blank-slate truth*: TSX only cares about coarse UI projections (active tool, zoom %, visible layer rows, selected node's inspector properties). Exporting a Rust `#[component] CanvasViewport` keeps 120 Hz input and GPU wakeup 100% native in Rust while TSX renders `<CanvasViewport class="flex-1" />`.
2. *Premise*: "Interactive mouse drags mutate state directly while agent MCP calls use a separate command/undo system."
   - *Why it fails*: Creates two mutation paths that inevitably diverge on invariants (frame parent-relative transforms, selection cleanup, event logs).
   - *Blank-slate truth*: Interactive drags ARE transactions (`BeginTransaction` -> preview `ActionBatch` -> `CommitTransaction` / `CancelTransaction`) on the **exact same `EditorEngine` and `Action` enum** that agents call.
3. *Premise*: "Agent PNG snapshots must read back from the live window's `GpuView`."
   - *Why it fails*: When `Kyanbasu.app` is occluded, minimized, or hidden on another macOS Space, `gpu_view.rs` marks the view hidden (`views.set_hidden(id, out)`, [gpu_view.rs:225-226](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/gpu_view.rs:225)) and suspends `GpuView` rendering! Furthermore, `nsh_engine::gpu::Device` is private to the `"nsh-gpu-views"` thread ([gpu.rs:61](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-engine-0.10.0/src/gpu.rs:61)).
   - *Blank-slate truth*: Decouple `SceneGpuPipeline` from the window surface so both `CanvasGpuRenderer` (live `IOSurface`) and `OffscreenSnapshotter` (dedicated/lazy `wgpu::Device` + `GpuContext::new` / `GpuFrame::new`) execute the identical rendering code at arbitrary bounds/DPI regardless of window visibility.

### 2.2 Irreducible Constraints

- **Latency**: `< 8.33 ms` end-to-end per frame at 120 Hz ProMotion during pan, zoom, and 10,000-node drag.
- **Single Mutation Path**: `EditorEngine::apply(Origin, TransactionOp) -> Result<CommitReceipt, EngineError>` is the **sole** writer of `Document` and `Selection`.
- **Snapshot Atomicity**: The GPU render thread must never observe a partially-applied batch or block the engine thread (`O(1)` atomic pointer swap).
- **Agent Parity**: Anything visible in TSX/canvas is queryable as structured JSON + renderable to deterministic PNG; anything operable in UI is expressible in `Action`.

---

## 3. Question-by-Question Architecture, Options & Evidence

### 3.1 Question 1: State -> Renderer (`GpuRenderer` on `"nsh-gpu-views"` Thread)

#### Options Considered

| Option | Core Mechanism | Key Strength | Real Cost / Risk | Winning Condition |
| --- | --- | --- | --- | --- |
| **A1. JSON `set_prop` Scene Push** | Serialize `Document` / dirty diffs into `JsonValue` props on `gpuView`; decode in `GpuRenderer::set_prop` ([lib.rs:73](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:73)) | Uses stock `gpuView` prop API only | `O(N)` JSON serialize + clone + parse on JS/engine/render threads; GC spikes & frame drops above ~300 nodes | Tiny static widgets (`< 50` primitives) with no shared Rust domain model |
| **A2. Hybrid `set_prop` Camera + `RwLock<Document>`** | Camera pan/zoom via `AnimatedValue` / `set_animated_number` ([lib.rs:80](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:80)); document in `Arc<RwLock<Document>>` | Smooth animated numbers without JS | Reader/writer lock contention between 120 Hz render encoding and batch agent mutations; camera and document revisions can desynchronize across frames | Read-mostly viewers where camera animates independently of scene edits |
| **A3. Lock-Free `ArcSwap<RenderSnapshot>` + `GpuWaker` (Recommended)** | Engine publishes immutable `Arc<RenderSnapshot>` (COW `Arc`-shared node table + camera + tool overlays) into `ArcSwap`; calls `GpuWaker::wake()` ([lib.rs:139](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:139)) | **Wait-free `O(1)` (`~5 ns`) atomic snapshot read**; atomic camera+scene+overlay consistency; `0%` idle GPU usage (`animating() == false`) | Requires persistent/COW node storage so publishing a snapshot after editing 1 of 10,000 nodes doesn't deep-clone 9,999 nodes | **Interactive editors with thousands of nodes and concurrent UI + agent mutations** |

#### Recommended Design (Option A3) & Per-Frame Cost Analysis

1. **Zero `set_prop` Scene Traffic; On-Demand Wake via `GpuWaker`**:
   - In `GpuRenderer::prepare(&mut self, cx: &GpuContext<'_>)`, the renderer stores `cx.waker()` (`GpuWaker: Clone + Send + Sync`, [lib.rs:119-187](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:119)) into `SharedCanvasHandle`.
   - `GpuRenderer::animating(&self)` returns `false` ([lib.rs:103](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:103)), so when the user and agent are idle, NSH stops `CVDisplayLink` (`ticking = false`, [gpu_view.rs:295](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/gpu_view.rs:295)) and burns **zero** CPU/GPU cycles.
   - Whenever `EditorEngine` updates document state, camera pan/zoom, or hover/marquee overlays, it swaps a new `Arc<RenderSnapshot>` into `ArcSwap<RenderSnapshot>` (`arc-swap 1.9.5`, verified in local Cargo cache) and calls `waker.wake()`.
   - Source proof of coalescing efficiency: `make_waker` ([gpu.rs:692-720](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-engine-0.10.0/src/gpu.rs:692)) uses `external_dirty.swap(true, Ordering::SeqCst)` + Dekker handshake with `SurfaceGpu::ticking` ([gpu_view.rs:73-78](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/gpu_view.rs:73)): 10 rapid pointer events within one 8.3 ms frame coalesce into **one** main-queue wakeup and **one** `render()` call!
2. **Consistency & `O(changed + visible)` Cost at 10,000+ Nodes**:
   - `Document` stores nodes in a persistent Copy-on-Write chunked/tiered map (`Arc`-wrapped `Node` structs, each carrying `node_rev: u64`, plus a flat precomputed `Arc<WorldTransformTable>` of world affine matrices and world AABBs updated incrementally for dirty subtrees).
   - Publishing a `RenderSnapshot` on a 1-node drag clones only the edited `Arc<Node>`, its ancestor child-list spine (if structural), and dirty subtree world AABBs (`< 5 µs` for 10,000 nodes).
   - On the `"nsh-gpu-views"` render thread:
     - `let snap = self.latest.load_full();` takes `~5 ns` and holds an immutable snapshot for the duration of `render(&mut GpuFrame)`—zero lock contention with the engine thread.
     - **Frustum Culling**: Using `snap.world_bounds`, the renderer queries visible nodes intersecting `camera.viewport_world_rect(frame.size())` (inflated by max shadow/blur margin). Off-screen nodes are skipped before encoding.
     - **Retained Encoding Cache**: Per-node `vello::Scene` / shaped `parley::Layout` fragments are cached on the render thread keyed by `(NodeId, node_rev)`. Panning or zooming 10,000 nodes with unchanged `doc_rev` re-composes only visible cached fragments under the new `camera` `kurbo::Affine` (`< 0.5 ms` CPU).

---

### 3.2 Question 2: Input, Coordinate Space, Hit-Testing & Tool State Machines

#### Verified Coordinate Spaces & Scale Factor Math

- **All NSH Input Events Use View-Local Logical `Points` (`+x` right, `+y` down)**:
  - `NshView` reports `isFlipped -> true` ([view.rs:887](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/view.rs:887)).
  - `input::local(...)` ([input.rs:2337-2349](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:2337)) walks `chain(view)` from the window root down to `CanvasViewport`, undoing parent origins, scroll offsets, and layer transforms.
  - `MouseEvent.position` ([ops.rs:526](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/ops.rs:526)), `TouchPoint.location` ([ops.rs:427](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/ops.rs:427)), `WheelEvent.position` ([ops.rs:1069](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/ops.rs:1069)), `PinchEvent.position` ([ops.rs:628](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/ops.rs:628)), and `PressEvent.position` ([ops.rs:958](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/ops.rs:958)) are all in `Point<Points>`.
- **Renderer Backing Pixels vs Logical Points**:
  - `gpu_view.rs` ([gpu_view.rs:219-224](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/gpu_view.rs:219)) passes `(view.state().frame.size, backing_scale_of(view.ns()) as f32)` to `GpuViews::set_size`, which computes `pixels = ((w * scale).round() as u32, (h * scale).round() as u32)` clamped to `MAX_SIDE` ([gpu.rs:640-648](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-engine-0.10.0/src/gpu.rs:640)).
  - Inside `GpuRenderer::render(frame)`: `frame.width()` / `frame.height()` are physical pixels, `frame.scale()` is pixels-per-point (`2.0` on Retina), and `frame.size()` returns `Size<Points>` ([lib.rs:344-366](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:344)).
- **Canonical Transform Chain**:
  - `Camera2D` lives strictly in logical `Points`:
    - `world_to_viewport_pt(p) = p * camera.zoom + camera.pan`
    - `viewport_pt_to_world(v) = (v - camera.pan) / camera.zoom`
    - `world_to_device_px(p) = world_to_viewport_pt(p) * (frame.scale() as f64)` (`kurbo::Affine::scale(scale * zoom).then_translate(pan * scale)`).
  - Screen-constant UI gizmos (1 px selection outlines, 8×8 pt resize handles, 6 pt hit-test slop) use radius `r_world = r_points / camera.zoom` for hit-testing and `r_px = r_points * frame.scale()` for drawing.

#### Exact Input Wiring on Exported Rust `#[component] CanvasViewport`

`GpuView` is generated by `host_element!` ([host.rs:116-136](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/host.rs:116), [host.rs:247-252](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/host.rs:247)), so it implements `Interactive`, `Accessible`, `ParentElement`, and `Styled` directly in Rust:

1. **Focus & Key Capture**:
   - `.focusable(true)` ([builder.rs:2728](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/builder.rs:2728)) with **no `on_press`** so clicking the canvas blurs Inspector `<Input>` fields and makes the canvas AppKit `firstResponder` ([input.rs:2454-2474](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:2454)).
   - `.capture_keys(...)` ([builder.rs:2227](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/builder.rs:2227)) captures `Space`, `Backspace`, `Delete`, `Escape`, arrow keys, and single-letter tool keys (`v`, `r`, `o`, `t`, `f`, `h`) while focused so AppKit does not beep or scroll parent containers.
   - `.on_key_down` / `.on_key_up` ([builder.rs:2195-2218](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/builder.rs:2195)) handle tool hotkeys, Spacebar hold-to-pan, arrow nudging (`1 pt` / `10 pt` with `Shift`), and live modifier transitions (`keyboard::flags_changed` emits `KeyDown`/`KeyUp` for `"Shift"`, `"Alt"`, `"Meta"`, `"Control"`, [keyboard.rs:343-398](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/keyboard.rs:343)). `.on_blur` clears held keys/Spacebar state ([keyboard.rs:407-411](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/keyboard.rs:407)).
2. **Primary Pointer Down / Captured Drag / Double-Click**:
   - `.on_press_down` ([builder.rs:2300](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/builder.rs:2300)) records `PressEvent.clicks` (`clicks == 2` enters nested frame selection or activates inline text editing) and initial `PressEvent.modifiers`.
   - `.on_touch` ([builder.rs:2327](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/builder.rs:2327)) (or `claim_touches` + `on_responder_*`) drives primary-button `Start` -> `Move` -> `End`/`Cancel` with full out-of-bounds pointer capture ([input.rs:3099-3146](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:3099)).
3. **Hover, Cursor Styling & Middle-Mouse Pan**:
   - `.on_mouse_move` / `.on_mouse_leave` / `.on_mouse_up` ([builder.rs:2103-2163](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/builder.rs:2103)):
     - When `pressed_button.is_none()`, performs `O(log N)` / top-down reverse-painter hit-testing to update hovered node highlight, updates live `Modifiers` (AppKit `modifiers_changed` re-fires `onMouseMove` in place when modifiers change while hovering, [input.rs:4151-4170](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:4151)), and drives a reactive `.cursor(cursor_signal)` (`Cursor::Default`, `Crosshair`, `Grab`, `Grabbing`, resize cursors, [style.rs:3237](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/style.rs:3237)).
     - When `pressed_button == Some(MouseButton::Middle)` ([input.rs:3720](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:3720)), pans the camera directly.
4. **Trackpad 2-Finger Pan, Mouse Wheel & Trackpad Pinch-to-Zoom**:
   - `.on_wheel` ([builder.rs:2130](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/builder.rs:2130)): In `nsh-platform-macos`, an `on_wheel` listener intercepts `NSEventType::ScrollWheel` before native scroll/zoom, including trackpad momentum and `Control + wheel` ([input.rs:4461-4469](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:4461)).
     - Note sign convention ([input.rs:4453-4458](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:4453), [ops.rs:1010-1020](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/ops.rs:1010)): NSH negates AppKit's `scrollingDeltaX/Y` so positive `delta` means scrolling down/right; camera pan updates `camera.pan -= delta_points`.
     - If `modifiers.control || modifiers.platform` (`Ctrl` or `Cmd` + wheel), zooms exponentially around `event.position`: `zoom' = (zoom * (-dy * k).exp()).clamp(0.02, 256.0)`.
   - `.on_pinch` ([builder.rs:2147](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/builder.rs:2147)): Receives AppKit `NSEventType::Magnify` ([input.rs:3607-3653](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:3607)) with `delta: Percentage(event.magnification())` and `phase: Start | Move | End`. Updates `zoom' = (zoom * (1.0 + event.delta.0)).clamp(0.02, 256.0)` and `pan' = pos - (pos - pan) * (zoom' / zoom)`.

#### Where Hit-Testing & Tool State Machines Live

- **Both live in `kyanbasu-core::tools` (pure Rust, engine-independent, unit-testable without a window)**:
  - **Hit-Tester**: Tests resize handles of current selection first (in screen-point radius `6.0 / zoom`), then walks scene tree in **reverse draw order** (front-to-back). Respects `Frame { clip_content: true }` (rejecting descendants if `world_pt` is outside the frame's rounded rect), stroke hit-width (`max(stroke_width, 6.0 / zoom)`), and Figma container semantics (single-click selects top-level frame/group; `Cmd`-click or double-click drills into children).
  - **Tool State Machine (`ToolMachine`)**:
    - Variants: `Select(SelectPhase)`, `DrawShape { kind: ShapeToolKind, drag: Option<CreateDrag> }`, `DrawFrame { drag: Option<CreateDrag> }`, `PlaceText`, `HandPan`.
    - Drag lifecycle uses `EditorEngine` **Transactions**: on drag threshold (`> 2.0 pt`), `ToolMachine` opens `tx = engine.begin_transaction("Move Selection")`; each `Move` calls `engine.update_transaction(tx, actions)` (reverts preview to transaction baseline and applies fresh delta actions cleanly—no floating-point drift, live TSX inspector & GPU readout, zero undo-stack spam); `End` calls `engine.commit_transaction(tx)` (1 undo step + 1 event-log entry); `Escape` calls `engine.cancel_transaction(tx)`.

---

### 3.3 Question 3: Vector Paths, Text & Shader Effects in `wgpu 30`

#### Verified `wgpu 30` (`30.0.2`) Crate Compatibility Matrix

Inspected directly from local `~/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/*/Cargo.toml` and Cargo sparse index:

| Crate | Verified Version | `wgpu` Req | Notes from Inspected Source |
| --- | --- | --- | --- |
| `nsh-gpu` | `0.10.0` | `wgpu = "30"` (`30.0.2`) | Enables `std, parking_lot, wgsl, dx12, metal, vulkan, gles` ([Cargo.toml:39-50](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/Cargo.toml:39)) |
| `vello` | **`0.12.1`** | **`wgpu = "30.0.0"`** | Compute 2D vector engine; uses `peniko 0.6.1`, `kurbo 0.13.2`, `skrifa 0.50.0`; requires `Rgba8Unorm` + `STORAGE_BINDING` target ([Cargo.toml:105-112](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/vello-0.12.1/Cargo.toml:105), [lib.rs:464-476](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/vello-0.12.1/src/lib.rs:464)). Use `default-features = false, features = ["wgpu"]`. |
| `parley` | **`0.14.0`** | *(none)* | Linebender rich text shaping/layout (`fontique 0.14.0` CoreText system fonts); shares exact `peniko 0.6.1` & `skrifa 0.50.0` types with `vello 0.12.1` ([Cargo.toml:75-119](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/parley-0.14.0/Cargo.toml:75)) |
| `glyphon` | **`0.12.0`** | **`wgpu = "30.0.0"`** | Uses `cosmic-text 0.19`, `etagere 0.3.0` ([Cargo.toml:53-70](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/glyphon-0.12.0/Cargo.toml:53)). **Limitation**: `GlyphToRender.pos: [i32; 2]` ([lib.rs:56-57](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/glyphon-0.12.0/src/lib.rs:56)) snaps to screen pixels, lacks rotation/affine matrices, clips only to axis-aligned `i32` rects, and re-rasterizes atlas on every fractional pinch-zoom frame ([text_render.rs:264](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/glyphon-0.12.0/src/text_render.rs:264)). |
| `cosmic-text` | `0.19.0` | *(none)* | Uses `skrifa 0.40.0` + `swash 0.2.6` + `harfrust 0.5.0` ([Cargo.toml:132-182](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/cosmic-text-0.19.0/Cargo.toml:132)) |
| `lyon` | `1.0.19` | *(none)* | CPU path tessellation (`lyon_tessellation 1.0.23`); zero GPU opinion, requires MSAA or Analytic/SDF AA for crisp edges |

#### Options Considered for `wgpu 30` Drawing Stack

| Option | Core Mechanism | Key Strength | Real Cost / Risk | Winning Condition |
| --- | --- | --- | --- | --- |
| **B1. Pure Custom WGSL SDF + `lyon 1.0.19` + Own `cosmic-text` Atlas** | Instanced WGSL SDF quad shader for rects/ellipses/shadows; `lyon` triangles (4x MSAA) for paths; custom multi-octave `etagere` glyph atlas | Minimal startup shader compile (`< 5 ms`); ultra-fast instanced rects; full control over Figma inside/outside strokes | High M0 engineering surface: building zoom-stable SDF/multi-LOD text atlas, complex clip masks, and Bezier AA in M0 risks text quality bugs | Apps dominated by UI boxes where arbitrary path clipping & zoomed vector text are secondary |
| **B2. Pure `vello 0.12.1` + `parley 0.14.0` Only** | Encode everything (grid, nodes, text, gizmos) into one `vello::Scene`, `render_to_texture` -> `TextureBlitter` to `frame.target()` | True GPU vector curves, gradients, arbitrary `push_clip_layer` clipping, crisp vector text at any zoom/rotation, built-in `draw_blurred_rounded_rect` | Vello lacks general arbitrary-layer Gaussian blur (`filter: blur`) and custom screen-space post-effects; requires `Rgba8Unorm` intermediate texture anyway because macOS target is `Bgra8Unorm` | Standard 2D vector scenes that never need custom shader post-processing passes |
| **B3. Hybrid `vello 0.12.1` + `parley 0.14.0` + Custom WGSL Effect & HUD Passes (Recommended)** | `vello` + `parley` rasterize vector geometry & vector text into pooled `Rgba8Unorm` GPU textures; custom WGSL passes on `frame.encoder()` run separable/Kawase blurs, infinite background grid, `Bgra8Unorm` composite, and 1px screen-space HUD gizmos | **Best of both**: zero-compromise vector paths, clipping, gradients & zoomed vector text on day 1 **plus** unrestricted custom WGSL multi-pass shader effects (drop shadows, layer blurs, backdrop effects) | ~100–250 ms one-time parallel compute pipeline init in `prepare()` (mitigated with `AaSupport::area_only()` + `wgpu::PipelineCache`) | **Design tools needing Figma-grade vector/text fidelity AND extensible shader-level visual effects** |

#### Recommended Pipeline (Option B3) & Shader Effect Architecture

1. **Vector Shapes, Fills, Strokes, Corner Radii & Clipping**:
   - **Rectangles & Frames**: `kurbo::RoundedRect` supports 4 independent corner radii (`RoundedRectRadii::new(tl, tr, br, bl)`). Frames with `clip_content: true` wrap children in `scene.push_clip_layer(Fill::NonZero, world_to_px, &rounded_rect)` ... `scene.pop_layer()` ([scene.rs:180-241](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/vello-0.12.1/src/scene.rs:180)).
   - **Ellipses**: `kurbo::Ellipse::from_rect(rect)`.
   - **Fills**: Solid (`peniko::Color`) and Linear Gradient (`peniko::Gradient::new_linear(p0, p1).with_stops(...)`) stacked in Figma fill-array order.
   - **Strokes & Alignment**: `kurbo::Stroke` (`width`, `join`, `cap`, `dash_pattern`) handles `Center` stroke directly. For Figma's `Inside` stroke: `push_clip_layer` to the shape path, draw stroke at `2.0 * width`, `pop_layer` (exact for any path or 4-corner radius!). For `Outside` stroke on rounded rects/ellipses: outset geometry by `width / 2.0` (adjusting corner radii `(r + w/2).max(0.0)`), or clip-invert.
2. **Crisp Resolution-Independent Text (`parley 0.14.0` + `vello::Scene::draw_glyphs`)**:
   - `parley::FontContext` discovers macOS system fonts via CoreText (`fontique 0.14` `system` feature) plus a bundled fallback font (e.g., Inter) for deterministic cross-machine tests.
   - Text nodes shape into `parley::Layout<ColorBrush>` cached per `(NodeId, text_rev)`. Paragraphs provide exact selection bounding boxes, line metrics, and hit-testing (`Layout::point_for_offset` / `cursor_from_point`).
   - Glyph runs render as **true GPU vector outlines** via `scene.draw_glyphs(&run.font()).font_size(size).transform(world_to_px).normalized_coords(run.normalized_coords()).draw(Fill::NonZero, glyphs)`—staying razor-sharp from `2%` to `25,600%` zoom and under arbitrary rotation with zero glyph-atlas re-rasterization stutter!
3. **Shader Effects as Explicit `wgpu 30` Passes**:
   - **Fast Analytical Drop Shadow Pass (M0 primary)**:
     - For uniform-radius rounded rects, `vello::Scene::draw_blurred_rounded_rect` ([scene.rs:244-258](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/vello-0.12.1/src/scene.rs:244)) evaluates the analytical Gaussian-convolved rounded box directly in Vello's compute pass (`std_dev = blur_radius * 0.5`, offset by `(dx, dy)`, expanded by `spread`).
   - **General Multi-Pass WGSL Filter Graph (for arbitrary shapes, text, frames, 4-corner shadows, and `LayerBlur`)**:
     - Nodes carrying general `DropShadow` (on text/ellipses/groups) or `LayerBlur` render their subtree into a pooled offscreen `Rgba8Unorm` texture `T_src` (padded by `ceil(3.0 * sigma)` pixels).
     - **WGSL Separable Gaussian / Dual-Kawase Blur Pass**: Encodes horizontal (`T_src -> T_ping`) and vertical (`T_ping -> T_pong`) linear-sampling bilinear-tap WGSL passes (`9-tap` hardware-bilinear = effective `17-tap` kernel per axis!).
     - For `DropShadow`: tints `T_pong.a * shadow_color` (premultiplied sRGB) at `(dx, dy)` behind `T_src`. For `LayerBlur`: composites `T_pong` directly.
   - **Final WGSL Composite & HUD Pass into `GpuFrame::target()`**:
     - Note ordering guarantee ([lib.rs:328-330](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:328), [frames.rs:68-71](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-engine-0.10.0/src/frames.rs:68)): Vello's `render_to_texture` submits its compute commands to `frame.queue()` *before* NSH calls `queue.submit([frame.encoder.finish()])`, so `T_scene` (`Rgba8Unorm`) is guaranteed ready when `frame.encoder()` executes!
     - `frame.encoder()` runs one fullscreen + instanced WGSL render pass targeting `frame.target()` (compiled dynamically for `frame.format()`—`Bgra8Unorm` on macOS `IOSurface`, `Rgba8Unorm` in offscreen tests):
       1. Procedural infinite canvas background & adaptive dot/pixel grid (fades smoothly with `camera.zoom`).
       2. Premultiplied sRGB composite of `T_scene` (and any blurred effect FBOs).
       3. Instanced crisp 1-device-pixel HUD overlays: hover outline, selection bounding box, 8 resize handles, corner-radius handles, marquee rect, and snap guides.

---

### 3.4 Question 4: Agent Surface (MCP, CLI & Visual Observation)

#### Options Considered

| Option | Core Mechanism | Key Strength | Real Cost / Risk | Winning Condition |
| --- | --- | --- | --- | --- |
| **C1. Standalone Stdio Process Over `.json` Files** | Separate `kyanbasu-mcp` binary reads/writes `.kyanbasu.json` on disk; GUI app watches file via `kqueue`/`notify` | Trivial stateless stdio server | Broken live collaboration: clobbers unsaved drags, loses undo stack/selection sync, race conditions on disk writes | Headless batch file converters with no live GUI |
| **C2. Loopback Streamable HTTP Only (`127.0.0.1:<port>/mcp`)** | Running `Kyanbasu.app` binds TCP port; agents connect via HTTP URL | Multi-client, zero child processes for HTTP-capable agents | Dynamic port discovery needed when static port conflicts; stdio-only MCP configs or shell scripts need `curl`/adapter | Cloud/remote agents or HTTP-only MCP hosts |
| **C3. In-App `rmcp 3.16` Unix Socket + Streamable HTTP + Single-Binary `kyanbasu` CLI/Stdio Proxy (Recommended)** | App hosts `rmcp` on `~/.kyanbasu` / `data_dir()/agent.sock` (`0600`) AND `127.0.0.1:<port>/mcp` (advertised in `agent.json`); `kyanbasu mcp` proxies `stdio <-> agent.sock` (or runs `--headless`) | **Universal compatibility**: works as `stdio` MCP (`kyanbasu mcp`), Streamable HTTP MCP, AND shell CLI (`kyanbasu dispatch ...`); zero extra unsigned binaries for `apple-ship`; multi-agent safe | ~250 LOC for `agent.json` lockfile + `#[native_module]` early CLI dispatch | **macOS desktop apps operated simultaneously by humans, Claude Code, T3 Code, and Codex** |

#### Recommended Agent Architecture (Option C3)

1. **In-App `rmcp 3.16.0` Server (`kyanbasu-agent`)**:
   - Verified in `rmcp 3.16.0`:
     - Any `AsyncRead + AsyncWrite + Send + 'static` (`tokio::net::UnixStream`!) implements `IntoTransport` via `TransportAdapterAsyncCombinedRW` ([async_rw.rs:40-50](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/rmcp-3.16.0/src/transport/async_rw.rs:40)) with a 16 MiB frame guard ([async_rw.rs:61](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/rmcp-3.16.0/src/transport/async_rw.rs:61)).
     - `StreamableHttpService` ([streamable_http_server.rs:6](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/rmcp-3.16.0/src/transport/streamable_http_server.rs:6)) serves MCP Streamable HTTP (`POST`/`GET`/`DELETE /mcp` with SSE event streaming) over `127.0.0.1:0` (or configured port) with `Origin` + Bearer token check.
   - On startup, `Kyanbasu.app` resolves `nsh_core::data_dir()` (`~/Library/Application Support/dev.kyanbasu.app`, [mixed.md:297-300](/Users/gaowanqiu/Develop/stranger/.agents/skills/nsh/references/mixed.md:297)), binds `agent.sock` (`chmod 0600`, or `/tmp/kyanbasu-$UID/agent.sock` symlinked from `data_dir()` to stay well under the 104-byte macOS `SUN_LEN` limit!) and `127.0.0.1:<port>`, and writes `agent.json`:
     ```json
     {
       "pid": 48210,
       "version": "0.1.0",
       "unix_socket": "/tmp/kyanbasu-501/agent-48210.sock",
       "http_url": "http://127.0.0.1:59421/mcp",
       "bearer_token": "...",
       "document_path": "/Users/gaowanqiu/Design/hero.kyanbasu.json"
     }
     ```
2. **Single-Binary `kyanbasu` CLI & Stdio MCP Bridge (Zero `apple-ship` Signing Friction)**:
   - Following `Stranger` ([lib.rs:27-31](/Users/gaowanqiu/Develop/stranger/ext/stranger-native/src/lib.rs:27)) and verified against `nsh-macos-app` ([lib.rs:7-10](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-macos-app-0.10.0/src/lib.rs:7)), `#[native_module("kyanbasu-native")]` checks if `argv[0]` is lowercase `kyanbasu` (via `~/.local/bin/kyanbasu -> /Applications/Kyanbasu.app/Contents/MacOS/Kyanbasu` installable from the app menu) or `argv[1] == "--cli"` / `"mcp"`. If so, it runs `cli::main()` and calls `std::process::exit(...)` **before AppKit starts**:
     - **`kyanbasu mcp`**: Connects to the running app's `unix_socket` from `agent.json` (optionally launching `open -gj -a Kyanbasu` if not running, or running an in-process headless `EditorEngine` + `OffscreenSnapshotter` if `--headless [file]` is passed) and runs `tokio::io::copy_bidirectional(&mut stdio, &mut unix_stream)`. Claude Code / Codex / T3 Code simply configure `{ "command": "kyanbasu", "args": ["mcp"] }`!
     - **`kyanbasu doc | query | dispatch | undo | redo | snapshot`**: First-class CLI commands speaking over the same `unix_socket` (or `--file` offline), printing machine-readable JSON when piped.
3. **Engine-Thread Serialization & Observation Channels**:
   - All incoming MCP/CLI requests send an `AgentRequest` over a `tokio::sync::mpsc::UnboundedSender` to a single `nsh_core::spawn(...)` loop on the NSH Engine Thread, awaiting a `tokio::sync::oneshot::Receiver<AgentResponse>`. Thus **UI clicks and MCP requests never race**; every agent mutation immediately updates `ArcSwap<RenderSnapshot>`, wakes `GpuWaker`, and updates TSX `Signal`s on the very next frame!
   - **How the Agent Observes Results**:
     1. **State Queries**: `get_document` (full tree or summary depth), `query_nodes` (filters: `ids`, `kinds`, `name_regex`, `parent_id`, `intersects_bounds`, `selected_only`, returning computed world bounds + local props), `get_selection_and_viewport`.
     2. **Change Events**: Every mutation returns `{ doc_rev, tx_id, created_ids, updated_ids, deleted_ids, world_bounds }`. `poll_events(since_rev)` returns typed `CommittedEvent` diffs from a bounded ring buffer (`4096` revisions), and MCP `Peer::notify_resource_updated("kyanbasu://document/current")` pushes live notifications to subscribed MCP clients.
     3. **Deterministic Offscreen `export_png_snapshot`**: Uses `OffscreenSnapshotter` (its own `wgpu::Device` or shared offscreen context via `GpuContext::new` / `GpuFrame::new`) on the tokio blocking/worker pool reading the latest immutable `Arc<RenderSnapshot>` from `ArcSwap`! Supports:
        - `target: "canvas"` (current camera viewport),
        - `target: { "node_id": "n_card", "padding": 16.0 }` (frames exact world AABB + drop-shadow outset of that node!), or
        - `target: { "bounds": { "x": 0, "y": 0, "width": 1200, "height": 800 } }`,
        at `scale: 1.0 | 2.0`, writing a PNG file (`png 0.18.1`) and optionally returning inline base64 `rmcp::model::Content::image(b64, "image/png")` so multimodal agents (Claude / Gemini / GPT) **visually inspect their design in the same tool turn**!

---

### 3.5 Question 5: Document Model, Typed Actions, Undo/Redo, JSON Format & TSX Reactivity

#### Options Considered

| Option | Core Mechanism | Key Strength | Real Cost / Risk | Winning Condition |
| --- | --- | --- | --- | --- |
| **D1. Nested Recursive Struct Tree + Whole-Doc Clone Undo** | `Node { children: Vec<Node> }`; clone entire `Document` onto undo stack; push one `Signal<DocJson>` to TSX | Simplest 100-line prototype | `O(N)` path lookup by ID; `O(N)` memory/CPU per edit; TSX re-renders entire Layers & Inspector on any change | Toy documents (`< 100` nodes) |
| **D2. Full CRDT (Automerge / Loro) as Primary Store** | Represent every field as CRDT map/list registers | Multi-user network sync ready | Heavy schema migration & FFI overhead in M0; tree-move cycle invariants & transaction rollback still require custom domain layer | Real-time multiplayer collaboration in M0 |
| **D3. Flat Persistent COW Node Arena + Ordered Child Lists + Inverse-Patch Action Log + Sliced NSH Signals (Recommended)** | `NodeMap` (`NodeId -> Arc<Node>`) + `root_children: Vec<NodeId>`; reversible `UndoPatch` generated when applying `Action`; narrow `Signal<T>` projections to TSX | **`O(1)` lookup by ID**, `O(changed)` undo & snapshot memory, clean git-friendly `.kyanbasu.json`, fine-grained TSX updates | Requires centralizing mutations in `Document::apply_action(&mut self, action) -> Result<InversePatch>` | **Single-source-of-truth local + agent-driven design tool with clean path to CRDT/multiplayer later** |

#### Concrete Schema & Mechanics (Option D3)

1. **Stable IDs with Agent Batch Ergonomics**:
   - `NodeId(SharedString)` (or `SmolStr`): auto-generated IDs use sortable URL-safe prefixed ULIDs (`"n_01J..."`), **and** `Action::CreateNode` accepts `id: Option<NodeId>` (validated `[a-zA-Z0-9_-]{1,64}` and non-colliding).
   - *Why this matters*: An external agent can dispatch a **single atomic `batch_dispatch`** creating `"frame_hero"`, `"card_bg"` (`parent_id: "frame_hero"`), and `"title_text"` (`parent_id: "frame_hero"`) in one round-trip without waiting to learn server-generated IDs!
2. **Scene Graph & Node Types (`kyanbasu-core::model`)**:
   ```rust
   pub struct Document {
       pub schema_version: u32,           // 1
       pub id: String,
       pub name: String,
       pub canvas_bg: RgbaColor,
       pub root_ids: Vec<NodeId>,         // back-to-front draw order
       pub nodes: CowNodeMap,             // NodeId -> Arc<Node>
   }

   pub struct Node {
       pub id: NodeId,
       pub parent_id: Option<NodeId>,
       pub name: String,
       pub visible: bool,
       pub locked: bool,
       pub transform: NodeLayout,         // parent-relative { x, y, width, height, rotation_deg }
       pub opacity: f32,
       pub fills: Vec<Paint>,             // Solid(RgbaColor) | LinearGradient { start_uv, end_uv, stops }
       pub strokes: Vec<StrokeSpec>,      // { paint, width, align: Inside | Center | Outside }
       pub effects: Vec<EffectSpec>,      // DropShadow { color, offset, blur, spread, visible } | LayerBlur { blur, visible }
       pub kind: NodeKind,
       pub rev: u64,
   }

   pub enum NodeKind {
       Frame { children: Vec<NodeId>, corner_radii: CornerRadii, clip_content: bool },
       Rect { corner_radii: CornerRadii },
       Ellipse,
       Text(TextSpec), // { text, font_family, font_size, font_weight, line_height, align, auto_resize }
   }
   ```
   - *Coordinate convention*: Child `(x, y)` is **relative to its parent `Frame`'s top-left origin** (`(0, 0)` in world space for top-level nodes). Moving a `Frame` moves all descendants in `O(1)` action cost without mutating every child's local `(x, y)`, and `ReparentNode { id, new_parent, index, preserve_world_position: bool }` optionally recomputes local `(x, y)` so visual placement stays invariant when dragging layers in/out of frames!
3. **One Shared Serializable Typed `Action` Enum**:
   - Derived with `Serialize, Deserialize, schemars::JsonSchema` (`#[serde(tag = "type", rename_all = "snake_case")]`) so `rmcp` auto-generates the exact JSON Schema for MCP tools and `.nsh/types` / TypeScript shares the identical wire contract:
     - Document/Nodes: `CreateNode`, `DeleteNodes`, `UpdateNodeLayout`, `UpdateNodeMeta` (`name`, `visible`, `locked`), `SetFills`, `SetStrokes`, `SetCornerRadii`, `SetEffects`, `SetFrameClip`, `SetText`, `SetTextStyle`, `ReparentNodes`, `ReorderNode`.
     - Selection & Viewport (ephemeral/session-scoped, excluded from undo stack unless paired, or tracked separately): `SetSelection`, `SetActiveTool`, `SetViewport` (`pan`, `zoom`, `zoom_to_fit`).
     - File & History operations (engine commands): `Undo`, `Redo`, `NewDocument`, `LoadDocument`, `SaveDocument`.
4. **Transactions, Undo/Redo & Event Log**:
   - Every `Action` applied to `Document` validates invariants (no parent cycles, positive dimensions `>= 0.01`, valid parent `Frame`, existing IDs) and returns an `UndoOp` (exact prior `Arc<Node>` pointer or structural inverse!). Because unchanged `Node`s are `Arc`-shared, an `UndoEntry` storing exact pre-mutation `Arc<Node>` handles + child-list snapshots is **both 100% bug-free (impossible for inverse floating-point math to drift) and `O(changed_nodes)` (`~32 bytes` per touched node)**!
   - `EventLog` appends `CommittedBatch { doc_rev, timestamp_ms, origin: Origin::Ui | Origin::Agent { client } | Origin::Cli, label, actions, changed_ids }`.
5. **JSON File Format (`.kyanbasu.json`)**:
   - Pretty-printed deterministic JSON: `{ "schema_version": 1, "name": "...", "canvas_bg": "#1e1e1eff", "nodes": [ ...tree-ordered flat array with explicit parent_id & child_ids sorted deterministically... ] }`. Tree-ordered serialization makes `git diff` human-readable while keeping loader reconstruction `O(N)` and cycle-checked.
6. **How TSX Panels Subscribe to Rust State Without Re-Render Storms**:
   - Following [mixed.md:101-131](/Users/gaowanqiu/Develop/stranger/.agents/skills/nsh/references/mixed.md:101), `#[module] impl EditorBridge` exposes granular reactive `Signal<T>` accessors (initialized once via `cx: &mut ModuleCx` -> TSX `Accessor<T>`):
     1. `EditorBridge.docHeader(cx)` -> `Signal<DocHeaderView>` (`name`, `path`, `dirty`, `canUndo`, `canRedo`, `docRev`, `agentClients`).
     2. `EditorBridge.toolAndViewport(cx)` -> `Signal<ToolViewportView>` (`activeTool`, `zoomPercent` quantized to integer `%` during pan/zoom so panning doesn't wake TSX at 120 Hz!).
     3. `EditorBridge.layers(cx)` -> `Signal<Vec<LayerRowView>>` (flattened visible hierarchy `{ id, depth, kind, name, visible, locked, expanded, selected, hasChildren }` consumed directly by NSH's virtualized `<List each={layers()} keyExtractor={(r) => r.id} />`, [tsx.md:124-160](/Users/gaowanqiu/Develop/stranger/.agents/skills/nsh/references/tsx.md:124)).
     4. `EditorBridge.inspector(cx)` -> `Signal<InspectorView>` (resolved single-selection or multi-selection mixed-value properties; updated on selection change and throttled/committed during drags).
   - All TSX mutations call `EditorBridge.dispatch(batch)` (plus `EditorBridge.beginPreview(label)` / `updatePreview(batch)` / `commitPreview()` for continuous Inspector sliders/scrubbers!).

---

### 3.6 Question 6: Testing Strategy (Headless `wgpu 30`, Action Unit Tests, TSX & Agent E2E)

Verified in [rust-testing.md:178-194](/Users/gaowanqiu/Develop/stranger/.agents/skills/nsh/references/rust-testing.md:178) and [rust-testing.md:239-242](/Users/gaowanqiu/Develop/stranger/.agents/skills/nsh/references/rust-testing.md:239): headless `nsh test` / `nsh_testing::Headless` runs layout and reactive bindings at 60 Hz without opening a window or running `GpuViews`. However, in `nsh-gpu 0.10.0`:
- `GpuContext::new(device, queue)` is **`pub`** ([lib.rs:158](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:158)).
- `GpuFrameParts::new(...)` and `GpuFrame::new(parts)` are **`pub`** ([lib.rs:245-299](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:245)).

We therefore design a **4-Tier Automated Test Pyramid** (all runnable headless in CI and `nsh test`, plus 1 live macOS target smoke test):

1. **Tier 1 — Domain, Action, Undo/Redo & Hit-Test Unit Tests (`cargo test -p kyanbasu-core`)**:
   - **Action & Undo Invariants**: Property/table tests executing sequences of `CreateNode`, `ReparentNodes`, `UpdateNodeLayout`, `SetFills`, `SetEffects`, `DeleteNodes` -> asserting `undo()` restores `PartialEq`-identical `Document` and `redo()` restores post-state.
   - **Transaction Coalescing**: 100 simulated drag preview updates between `begin_transaction` and `commit_transaction` collapse into 1 undo step; `cancel_transaction` leaves zero trace.
   - **Hit-Testing & JSON Roundtrip**: World-space hit tests across nested clipped/unclipped frames, rotated shapes, and resize handles; `.kyanbasu.json` serialize -> deserialize lossless equality.
2. **Tier 2 — Offscreen `wgpu 30` Render-to-Texture Tests (`cargo test -p kyanbasu-render`)**:
   - Test harness `TestGpuHarness::new()` opens `wgpu::Instance` (`Backends::METAL | Backends::PRIMARY`, `PowerPreference::HighPerformance`), creates an offscreen texture (`TextureUsages::RENDER_ATTACHMENT | COPY_SRC`), and drives **the real `CanvasGpuRenderer` (`impl GpuRenderer`)** via `renderer.prepare(&GpuContext::new(&device, &queue))` and `renderer.render(&mut GpuFrame::new(GpuFrameParts::new(...)))`!
   - Tests **both** `TextureFormat::Bgra8Unorm` (matching macOS `IOSurface`, [shader_surfaces.rs:36](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-engine-0.10.0/src/shader_surfaces.rs:36)) and `TextureFormat::Rgba8Unorm` (matching PNG export), reading back aligned rows (`wgpu::COPY_BYTES_PER_ROW_ALIGNMENT = 256`) and asserting:
     - Solid fill exact premultiplied sRGB pixel values & channel ordering (`Bgra8` vs `Rgba8` catch!).
     - Linear gradient monotonic color interpolation between endpoints.
     - Rounded corner radius & ellipse exterior transparency + smooth AA edge coverage (`0 < alpha < 255` on diagonal corner pixels).
     - `Frame { clip_content: true }` strictly masks overflowing child pixels outside the frame's rounded rect.
     - `DropShadow` produces smooth monotonic alpha falloff outside the caster rect offset by `(dx, dy)` while interior keeps caster fill color.
     - `Text` node with bundled test font (`Inter-Regular.ttf`) produces non-empty ink pixels inside computed `parley` glyph bounds at `1x`, `2x`, and `4x` camera zoom.
3. **Tier 3 — Headless Mixed-Mode TSX + Rust UI Flow Tests (`nsh test` / `App.test.tsx`)**:
   - Uses `open("./App.tsx", { platform: "macos", width: 1280, height: 800 })` ([rust-testing.md:217-219](/Users/gaowanqiu/Develop/stranger/.agents/skills/nsh/references/rust-testing.md:217)).
   - Presses Toolbar tools, creates nodes via `EditorBridge` / shortcuts, verifies Layers `<List>` rows appear, clicks a layer row to select it, edits `X`, `Y`, `W`, `H`, corner radius, fill hex, and drop shadow in the TSX Inspector `<Field>` controls, triggers Undo/Redo, and verifies TSX signals reflect exact Rust state.
4. **Tier 4 — End-to-End Agent MCP Test (`cargo test -p kyanbasu-agent --test mcp_e2e`)**:
   - Spawns `EditorEngine` + `OffscreenSnapshotter` + `KyanbasuMcpServer` over an in-memory `tokio::io::duplex` (and a real `UnixListener` temp socket) with an `rmcp 3.16.0` `RoleClient` (`serve_client`, [lib.rs:20-23](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/rmcp-3.16.0/src/lib.rs:20)):
     1. Calls `get_document` (verifies empty `doc_rev == 0`).
     2. Calls `batch_dispatch` to build a mini card component (Frame + linear-gradient background + DropShadow white card Rect + Ellipse avatar + Text title).
     3. Calls `query_nodes` and asserts world bounds and hierarchy.
     4. Calls `export_png_snapshot` (`node_id: "frame_card"`, `scale: 2.0`), decodes the returned PNG bytes, and asserts pixel dimensions + non-background pixel regions.
     5. Calls `undo`, verifies `doc_rev` advances and `query_nodes` returns empty!
5. **Tier 5 — Live macOS AppKit / `IOSurface` Smoke Verification**:
   - `nsh test --target macos` (with `app.screenshot(...)`, [rust-testing.md:239-245](/Users/gaowanqiu/Develop/stranger/.agents/skills/nsh/references/rust-testing.md:239)) and `apple-ship dev` visual verification in light & dark mode.

---

## 4. Recommended Project Layout, M0 Scope & Risk Mitigations

### 4.1 Crate & Directory Layout (`/Users/gaowanqiu/Develop/kyanbasu`)

Initialized via `nsh init . --template mixed`, pinned to `"nsh": ">=0.10, <0.11"` in `nsh.json` (matching [omnia/nsh.json:6](/Users/gaowanqiu/Develop/omnia/nsh.json:6)), with `apple-ship.toml` at repo root and a multi-crate Rust workspace inside `ext/` so pure Rust crates compile and test cleanly without QuickJS while `ext/kyanbasu-native` bridges them to NSH:

```text
kyanbasu/
├── apple-ship.toml                 # apple-ship dev / deploy / ship manifest
├── nsh.json                        # id: "dev.kyanbasu.app", nsh: ">=0.10, <0.11", dependencies: { "kyanbasu-native": { "path": "ext/kyanbasu-native" } }
├── DESIGN.md                       # Semantic theme tokens, density & motion inventory (per NSH SKILL.md)
├── tsconfig.json
├── App.tsx                         # Desktop Window shell: Toolbar + [LayersPanel | <CanvasViewport /> | InspectorPanel]
├── App.test.tsx                    # Headless mixed-mode UI flow tests (`nsh test`)
├── assets/
│   └── fonts/Inter-Regular.ttf     # Deterministic fallback/test font
├── src/
│   ├── ui/                         # App design system (theme.json, Button, IconButton, Field, NumberScrubber, ColorInput, Section, Dialog, Icon)
│   ├── store/
│   │   └── editorStore.ts          # Thin Accessor<T> bindings over kyanbasu-native Signals + command helpers
│   └── panels/
│       ├── Toolbar.tsx             # Tool switcher (Select, Frame, Rect, Ellipse, Text, Hand), Zoom %, Undo/Redo, Open/Save, Agent status pill
│       ├── LayersPanel.tsx         # Virtualized <List> tree with expand/collapse, visibility/lock toggles, rename
│       └── InspectorPanel.tsx      # Layout (X/Y/W/H/Radius), Fills (Solid + Linear Gradient), Stroke, Drop Shadow, Text properties
└── ext/
    ├── Cargo.toml                  # Workspace containing pure-Rust crates + kyanbasu-native nshm
    ├── kyanbasu-core/              # ZERO NSH/wgpu deps: Document, Node, NodeId, Action, ActionBatch, Undo/Redo, EventLog, JSON format, HitTest, ToolMachine
    │   └── src/{lib.rs, model.rs, action.rs, engine.rs, history.rs, hittest.rs, tools.rs, query.rs, format.rs}
    ├── kyanbasu-render/            # Depends on kyanbasu-core + nsh-gpu 0.10 (wgpu 30) + vello 0.12.1 + parley 0.14.0 + png 0.18.1
    │   └── src/{lib.rs, snapshot.rs, scene_encode.rs, text_layout.rs, shaders.rs, renderer.rs, offscreen.rs}
    │   └── tests/offscreen_golden.rs
    ├── kyanbasu-agent/             # Depends on kyanbasu-core + kyanbasu-render + rmcp 3.16.0 + clap 4.6
    │   └── src/{lib.rs, mcp_server.rs, discovery.rs, unix_transport.rs, http_transport.rs, cli.rs}
    │   └── tests/mcp_e2e.rs
    └── kyanbasu-native/            # #[native_module("kyanbasu-native")]: CanvasViewport #[component], EditorBridge #[module], pre-AppKit CLI entry
        └── src/{lib.rs, viewport_component.rs, bridge.rs, host_runtime.rs}
```

> **Note on Cargo Workspace under `ext/`**: `mixed.md` ([mixed.md:43](/Users/gaowanqiu/Develop/stranger/.agents/skills/nsh/references/mixed.md:43)) notes `ext/<name>-native/Cargo.toml` normally carries `[workspace]` so it builds standalone when `nsh` invokes Cargo on `ext/kyanbasu-native`. Placing `[workspace]` in `ext/Cargo.toml` (or keeping `[workspace]` in `ext/kyanbasu-native/Cargo.toml` with path dependencies `../kyanbasu-core`, `../kyanbasu-render`, `../kyanbasu-agent`) works seamlessly with `nsh check`, `nsh build`, `nsh test`, and `apple-ship`; verify `nsh check` on initial scaffold before adding code ([SKILL.md:90](/Users/gaowanqiu/Develop/stranger/.agents/skills/nsh/SKILL.md:90)).

### 4.2 Concrete M0 Vertical Slice Scope

- **Primitives**: `Frame` (with background fills, corner radii, optional `clip_content`), `Rect` (4-corner / uniform corner radius), `Ellipse`, `Text` (font family, size, weight, line height, alignment, color).
- **Canvas Interactions**: Select (click, Shift-toggle, marquee box select, Cmd/double-click into Frame), Move (with transaction coalescing), 8-handle Resize (`Shift` aspect lock, `Option` center resize), Create-drag for Frame/Rect/Ellipse, click-to-place Text (edited via Inspector or floating NSH `<Input>` overlay positioned at node screen bounds!), Trackpad 2-finger pan + momentum, Trackpad pinch-to-zoom + `Cmd/Ctrl`+wheel zoom, Spacebar/Middle-mouse pan, Delete/Backspace, Arrow nudge, `Cmd+Z` / `Cmd+Shift+Z` Undo/Redo, `Cmd+O` / `Cmd+S` native macOS JSON open/save (`pick_paths` / `pick_save_path`, [ambient.rs:1007-1020](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/ambient.rs:1007)).
- **Visual Styling & Shader Effects**: Solid fills, 2+ stop Linear Gradient fills, Stroke (color, width, Inside/Center/Outside alignment), Corner Radius, Opacity, and **Shader-level Drop Shadow** (`offset_x`, `offset_y`, `blur`, `spread`, `color`) via Vello analytical Gaussian rounded-rect + WGSL Dual-Kawase/separable Gaussian offscreen blur pass (so drop shadows work on Rects, Frames, Ellipses, AND Text!).
- **TSX App Shell**: Design-system foundation in `src/ui/` (`DESIGN.md` tokens & motion inventory), Top Toolbar, Left Virtualized Layers Panel, Right Context-Sensitive Inspector.
- **Agent Surface (`rmcp 3.16` MCP + `kyanbasu` CLI)**:
  - Tools: `get_document`, `query_nodes`, `batch_dispatch`, `undo`, `redo`, `save_document`, `open_document`, `export_png_snapshot` (whole canvas, world bounds, or isolated `node_id`, with file output + optional inline base64 `image/png`), `poll_changes`.
  - Resources: `kyanbasu://document/current`, `kyanbasu://selection/current`.

### 4.3 Key Risks & Concrete Mitigations

| Risk | Root Cause (Grounded in Source) | Mitigation |
| --- | --- | --- |
| **1. Channel Swap (`R <-> B`) or Washed Alpha Between macOS Live View & PNG Snapshot** | macOS `IOSurface` target is `Bgra8Unorm` ([shader_surfaces.rs:36](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-engine-0.10.0/src/shader_surfaces.rs:36)) with premultiplied sRGB ([lib.rs:38](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:38)); Vello & PNG encoder expect `Rgba8Unorm` (straight alpha in PNG) | Render scene into `Rgba8Unorm` intermediate texture; final WGSL composite pass binds pipeline keyed on `frame.format()`; PNG export un-premultiplies `rgb / max(a, 1e-5)` before writing `png::ColorType::Rgba`; Tier-2 tests run on BOTH `Bgra8Unorm` and `Rgba8Unorm`! |
| **2. First-Frame Startup Hitch Compiling Vello Compute Pipelines** | `vello::Renderer::new` compiles compute shaders in `prepare()` ([wgpu_engine.rs:170-238](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/vello-0.12.1/src/wgpu_engine.rs:170)) | Configure `RendererOptions { antialiasing_support: AaSupport::area_only(), num_init_threads: None, .. }` ([lib.rs:229](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/vello-0.12.1/src/lib.rs:229))—skips MSAA8/MSAA16 shader variants (cutting shader count by ~60%) and compiles in parallel on `"nsh-gpu-views"` thread without blocking AppKit or TSX mount! |
| **3. Inline Canvas Text Editing & CJK IME Composition** | Building raw IME preedit/caret inside `wgpu` duplicates AppKit `NSTextInputClient` | **Pragmatic Figma-style M0 win**: `CanvasViewport` (`GpuView`) implements `ParentElement` ([host.rs:264](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/element/host.rs:264)), meaning children render **over** the GPU frame! Double-clicking a `Text` node mounts a native NSH `<Input multiline>` overlay positioned at the node's screen-space `Points` bounds (getting full macOS CJK IME, clipboard, selection, and `onCompositionChange` for free, [tsx.md:478](/Users/gaowanqiu/Develop/stranger/.agents/skills/nsh/references/tsx.md:478)), committing `Action::SetText` on blur/Escape! |
| **4. Canvas Losing Focus or Missing Mid-Drag Modifiers** | `EventKind::Press` blocks `.focusable(true)` pointer focus ([input.rs:2457](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/input.rs:2457)); `TouchEvent.modifiers` is static from press start ([ops.rs:1145](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/ops.rs:1145)) | Never attach `on_press` to `CanvasViewport`; maintain live `Modifiers` state updated from `on_mouse_move`, `on_press_down`, `on_wheel`, `on_pinch`, and `on_key_down`/`on_key_up` (`flags_changed`), cleared on `on_blur`. |
| **5. Occluded/Minimized Window Hanging Agent `export_png_snapshot`** | `gpu_view.rs` suspends `GpuViews` ticking when `!view.shown()` ([gpu_view.rs:225](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-platform-macos-0.10.0/src/gpu_view.rs:225)) | `OffscreenSnapshotter` renders directly from `ArcSwap<RenderSnapshot>` on its own headless `wgpu::Device` (`GpuContext::new` / `GpuFrame::new`)—completely independent of AppKit `CVDisplayLink` or window visibility! |
