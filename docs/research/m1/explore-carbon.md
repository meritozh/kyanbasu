# Kyanbasu (キャンバス) — M1 Complete Architecture Proposal (`explore-carbon`)

- **Council Node**: `explore-carbon` (`explore` + `first-principles` + `options` + `evidence`)
- **Date**: 2026-12-20
- **Repo Baseline Inspected**: `/Users/gaowanqiu/Develop/kyanbasu` at `HEAD` `213d550` (`git status` clean; zero repo edits made)
- **Toolchain & Core Pins Inspected**: `rustc 1.100.1`, `nsh 0.10.0` (`nsh.json` `>=0.10, <0.11`), `nsh-core 0.10.0`, `nsh-gpu 0.10.0`, single `wgpu 30.0.2`, `parley 0.14.0`, `swash 0.2.11`, `etagere 0.3.1`, `rmcp =3.16.0`, `nsh-dev =0.10.0` under `cfg(any())`.
- **Scratch Proof & Benchmarks**: `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/` (`cargo test --release --offline`, 5/5 passing on **Apple M4 Max (Metal)**).

---

## 0. Executive Summary

Kyanbasu M0 established a clean, lock-short single-mutation architecture: every edit from TSX, native canvas input, keyboard shortcuts, CLI, external MCP, and the in-app ACP panel enters `kyanbasu_core::Session::dispatch` ([session.rs:347](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/session.rs:347)), validates on a cloned `Draft`, records `Arc<Node>` swap undo entries ([history.rs:42](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/history.rs:42)), and publishes an immutable `Arc<RenderSnapshot>` into an `ArcSwap` ([session.rs:850](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/session.rs:850)). The M0 leftovers (`N3`, `N4`, `N7`, `N8`) and Codex strict config posture check are already landed on `main` (`3de74c2`, `213d550`).

To deliver all **eight binding M1 features** without violating any invariant or touching any locked crate version, M1 should evolve along five structural decisions:

1. **Rigid $SE(2)$ Node Transform + `Affine2D` World Algebra**: Add `rotation: f32` (degrees clockwise around local center `(x + width/2, y + height/2)`) to `NodeInit`, plus `NodeKind::Group { children }`. Because containers only translate and rotate (resizing updates child `x, y, width, height`), every node's local-to-world transform closes exactly in $SE(2)$ (`world_center`, `half_size`, `world_angle`), while `Affine2D` (`kurbo::Affine`) drives general hit-testing, path transforms, and reparenting (`preserve_world: true`).
2. **Analytic SDF Rotated Clip Stack + Unified 4x MSAA Scene Pass + Pooled Offscreen Effect DAG**:
   - Replace M0's axis-aligned `set_scissor_rect`-only frame clipping with a **GPU `ClipFrame` storage-buffer chain** (inverse rotated transform + 4 corner radii + `parent` index) paired with a coarse screen-AABB scissor. In our Metal proof (`proof_b`), Analytic SDF clipping achieved **178 smooth subpixel AA levels** (vs **0** for `1x` Stencil and **2** for `4x MSAA` Stencil) in **one single draw call** (`339–748 µs` median for 1,000 clipped rotated nodes at `1600×1200`).
   - Render tessellated `kurbo 0.13.2` + `lyon_tessellation 1.0.23` vector paths (and `linesweeper 0.5.0` exact Bezier boolean ops) in the **same painter-ordered render pass** as SDF shapes, `R8Unorm` glyphs, and `Rgba8UnormSrgb` images using an on-tile **4x MSAA attachment (`StoreOp::Discard`) resolving to `1x`** under an explicit shared `wgpu::PipelineLayout`.
   - Execute `LayerBlur` (and group/subtree opacity isolation) as bottom-up tight-AABB padded offscreen FBOs (`T_src -> T_ping -> T_pong` two-pass separable premultiplied Gaussian blur), and route the main pass through a pooled `T_scene` (`RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_SRC`) **only** when a visible `BackgroundBlur` node exists. Our 1,000-node full M1 composite benchmark (750 rotated/clipped SDF shapes + 245 Bezier paths @ 4x MSAA + 4 LayerBlurs + 1 BackgroundBlur at `1600×1200` `Bgra8Unorm`) rendered in **`1.10–2.32 ms` median (`2.04–2.48 ms` p95)**—under **30%** of the `8.33 ms` 120 Hz budget.
3. **Zero-Jitter Inline Text Editing via `nsh` Invisible 1-pt IME Sink + `parley::PlainEditor`**: Mount an invisible `1×line_height pt` native `input()` sink (`opacity(0.02)`, `pointer_events(PointerEvents::None)`, modeled directly on [nsh-base-0.10.0/src/editor/view.rs:1661-1791](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-base-0.10.0/src/editor/view.rs:1661)) inside `Canvas` at the view-space `parley::PlainEditor::ime_cursor_area()`. `CanvasRenderer` continues drawing the live rotated/clipped/shaded text, selection quads, IME preedit underline, and rotated caret on the GPU.
4. **Content-Addressed `AssetStore` + Version 2 `.kyan` Schema with Lossless M0 (`version: 1`) Migration**: Bump `.kyan` to `version: 2` in M1a with `migrate_v1_to_v2` so all M0 files open unchanged. Store decoded/encoded image blobs in an immutable `Arc`-shared `AssetStore` keyed by `sha256:<hex>` so `history::Entry` remains cheap pointer swaps. (Three disk storage options—embedded `.kyan` table, `.kyan` package bundle, and sidecar `.kyan.assets/`—are compared in §3.4 for user decision.)
5. **Confirmed Phase Order `M1a → M1b → M1c → M1d`** with v2 file migration and Analytic SDF rotated frame clipping pulled cleanly into **M1a**.

---

## 1. Explore Map: Codebase Reality, M0 Leftover Status, Constraints & Unknowns

### 1.1 Current Workspace Map & M0 Leftover Status (`HEAD 213d550`)

| Area | Inspected Files (`path:line`) | Verified Reality & Constraints |
|---|---|---|
| **M0 Leftovers** | [fix-m0-leftovers.md:1-25](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/fix-m0-leftovers.md:1), [fix-codex-config-origin.md:1-31](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/fix-codex-config-origin.md:1), [architecture.md:508-520](/Users/gaowanqiu/Develop/kyanbasu/docs/architecture.md:508) | **Already fixed on `main`**: `N3` (agent selection blocked during user opacity scrub), `N4` (`ZoomActivity` reuses nearest glyph bucket during pinch/wheel zoom), `N7` (`Open`/`Save` I/O outside `editor` mutex with identity recheck, [session.rs:364-413](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/session.rs:364)), `N8` (locked nodes filtered from multi-select press, [tools.rs:353-359](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/tools.rs:353)), and Codex strict `sessionFlags` check (`213d550`). **Remaining minor M0 debt** to fold into M1a: `N5` ([lib.rs:40-44](/Users/gaowanqiu/Develop/kyanbasu/ext/kyanbasu-native/src/lib.rs:40) dispatches demo as `Origin::Ui`, starting dirty/undoable), `N6` ([session.rs:345](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/session.rs:345) doc comment vs `:570` `expected_rev` check), `N9` ([stream.rs:130](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-render/src/stream.rs:130) shape batches inherit last glyph `page`), and `engine.rs` undo proptest coverage of reparent/duplicate/cancel ([architecture.md:519-520](/Users/gaowanqiu/Develop/kyanbasu/docs/architecture.md:519)). |
| **Core Model & Undo** | [model.rs:11-281](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/model.rs:11), [document.rs:19-277](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/document.rs:19), [history.rs:10-86](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/history.rs:10), [file.rs:13-141](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/file.rs:13) | Flat `HashMap<NodeId, Arc<Node>>` (`MAX_DEPTH = 48`), `retired: BTreeSet<NodeId>` tombstones, nested JSON `.kyan` (`#[serde(deny_unknown_fields)]` on `FileData`, `Tree`, `NodeKind`, `NodePatch`, `Paint`, `Stroke`, `DropShadow`). Undo swaps `Option<Arc<Node>>` + `roots` + `names` + `tokens`—zero inverse arithmetic. |
| **Session & Exclusive Control** | [session.rs:105-891](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/session.rs:105), [command.rs:130-240](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/command.rs:130) | `check_gate` ([session.rs:530-547](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/session.rs:530)) runs under `editor` lock before `expected_rev`. `Command::SetControl` is `#[serde(skip)] #[schemars(skip)]` and rejected at public ingress (`:535`). When `Controller::Agent(a)` holds control, user `Origin::Ui` may only run `cmd.view_only()`, and user `Origin::Input` routes through `lower_view` ([session.rs:663-665](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/session.rs:663), [tools.rs:100-173](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/tools.rs:100)). |
| **Scene & Hit-Testing** | [snapshot.rs:152-519](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/snapshot.rs:152), [tools.rs:298-600](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/tools.rs:298) | `Scene::build` does one pre-order DFS in `O(N)`, computing axis-aligned `Rect`, intersected `clip: Option<Rect>`, `parley` `TextLayout`, and `Overlay`. Note: `Tool::Select` click on empty canvas currently clears selection and returns early without starting a marquee drag ([tools.rs:337-340](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/tools.rs:337)). |
| **GPU Renderer & Offscreen** | [scene.rs:15-291](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-render/src/scene.rs:15), [scene.wgsl:1-205](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-render/src/scene.wgsl:1), [atlas.rs:17-400](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-render/src/atlas.rs:17), [offscreen.rs:58-329](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-render/src/offscreen.rs:58) | Single SDF/glyph instanced pipeline (`layout: None`), `R8Unorm` `etagere` glyph atlas (`swash` raster capped at `256 ppem`, 4 horizontal subpixel bins), `set_scissor_rect` axis-aligned frame clip, separate `LoadOp::Load` overlay pass. `Offscreen` reuses a lazy private `wgpu::Device`. |
| **Native Glue, Agent & TSX** | [canvas.rs:95-203](/Users/gaowanqiu/Develop/kyanbasu/ext/kyanbasu-native/src/canvas.rs:95), [bridge.rs:91-364](/Users/gaowanqiu/Develop/kyanbasu/ext/kyanbasu-native/src/bridge.rs:91), [tools.rs:153-448](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-agent/src/tools.rs:153), [Inspector.tsx:74-339](/Users/gaowanqiu/Develop/kyanbasu/src/panels/Inspector.tsx:74) | `Canvas` captures fixed shortcut keys (`v,f,r,o,t,h,space,backspace,delete,escape,arrows`, [canvas.rs:108-133](/Users/gaowanqiu/Develop/kyanbasu/ext/kyanbasu-native/src/canvas.rs:108)). `Agent::apply` blocks `Save`/`Open`/`NewDocument` and path `export_png` on `AgentKind::Acp` with `ErrorKind::UserOnly` ([tools.rs:159-168, 376-378](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-agent/src/tools.rs:159)). TSX gates all mutation controls on `canEdit = control().owner === "user"` ([editor.ts:43](/Users/gaowanqiu/Develop/kyanbasu/src/store/editor.ts:43)). |

### 1.2 Four Non-Obvious Hardware / Crate Gotchas Discovered via Source & Scratch Compilation

1. **`GpuFrame::target()` Exposes `&wgpu::TextureView`, Not `&wgpu::Texture` ([nsh-gpu-0.10.0/src/lib.rs:334](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-gpu-0.10.0/src/lib.rs:334))**:
   - `wgpu::CommandEncoder::copy_texture_to_texture` requires `&wgpu::Texture`, which `GpuFrame` does not expose. Moreover, `Offscreen::read` allocates its export texture with `RENDER_ATTACHMENT | COPY_SRC` (**without** `TEXTURE_BINDING`, [offscreen.rs:267](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-render/src/offscreen.rs:267)).
   - **Consequence**: `BackgroundBlur` cannot `copy_texture_to_texture` directly from `frame.target()`. Whenever a snapshot has $\ge 1$ visible `BackgroundBlur` item, `SceneRenderer` must render the scene into a renderer-owned cached `T_scene: wgpu::Texture` (`RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_SRC`), crop-copy the backdrop from `T_scene`, blur, composite back into `T_scene`, and present to `frame.target()`. When no `BackgroundBlur` is visible, `SceneRenderer` renders straight to `frame.target()` (or 4x MSAA resolving straight to `frame.target()`) with zero full-screen copy.
2. **`wgpu 30.0.2` Auto-Derived `layout: None` Fails Across Multiple Entry Points**:
   - In M0 ([scene.rs:19](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-render/src/scene.rs:19)), `layout: None` worked because there was only one pipeline. In `wgpu 30.0.2`, two pipelines created with `layout: None` from the same WGSL module throw `Validation Error: Exclusive pipelines don't match` when sharing a `BindGroup` in one pass (verified in scratch run).
   - **Consequence**: M1 `SceneRenderer` must define an explicit shared `wgpu::BindGroupLayout` and `wgpu::PipelineLayout` across the SDF/glyph/image pipeline and the tessellated path pipeline.
3. **`taffy 0.16.1` Default Features Break `nsh-core 0.10.0` Compilation**:
   - `taffy 0.16.1` is already in both `Cargo.lock` files, **but** `taffy`'s `default` features include `"flexbox_balance"`, which adds `FlexWrap::Balance` and `FlexWrap::BalanceReverse`. `nsh-core` matches exhaustively on `FlexWrap` without wildcard arms at [nsh-core-0.10.0/src/core/layout_tree.rs:2245](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-core-0.10.0/src/core/layout_tree.rs:2245). Enabling default features on `taffy` breaks `nsh-core` with `E0004` (verified in scratch compile!).
   - **Consequence**: Either implement Figma's 1D Auto Layout directly in `kyanbasu-core` (~220 LOC, recommended in §3.5) or specify `taffy = { version = "=0.16.1", default-features = false, features = ["std", "taffy_tree", "flexbox"] }`.
4. **Dashed Strokes + Round/Square Caps Eat Dash Gaps**:
   - `kurbo::dash` cuts subpaths at exact arc-length intervals `[dash, gap]`. `LineCap::Round` or `Square` extends each dash by `+stroke_width / 2` on both ends (`+stroke_width` total), closing gaps when `gap <= stroke_width` (observed in `proof_c`).
   - **Consequence**: Default `StrokeCap` must remain `Butt` (matching SVG/Figma defaults), and Inspector/agent docs must note cap overhang on dashed strokes.

### 1.3 Explicitly Unverified Items (`[UNVERIFIED]`)

- **`[UNVERIFIED]` Live AppKit CJK IME Candidate Window Placement Over `gpu_view()`**: While `nsh-base-0.10.0`'s invisible `1-pt` `input()` sink pattern ([nsh-base-0.10.0/src/editor/view.rs:1661-1791](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-base-0.10.0/src/editor/view.rs:1661)) and `parley::PlainEditor` IME composition API ([parley-0.14.0/src/editing/editor.rs:350-420](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/parley-0.14.0/src/editing/editor.rs:350)) were inspected in source, live macOS Japanese/Chinese IME popup positioning over a `Canvas` child `<Input>` was not executed in a live GUI window during this read-only run.
- **`[UNVERIFIED]` Native Drag-and-Drop Image File Payload in Mixed TSX/Rust Canvas**: `nsh-platform-macos-0.10.0/src/file_drop.rs` exists in `nsh 0.10.0`, but end-to-end Finder drag-drop onto `Canvas` was not exercised at runtime; toolbar/inspector `pick_paths` + paste + MCP/CLI `import_image` provide guaranteed entry points even if Finder drop requires a follow-up hook.
- **`[UNVERIFIED]` `linesweeper 0.5.0` Degenerate Coincident Self-Intersecting Curves Under Fuzzing**: `linesweeper::binary_op` passed our curved boolean `Difference` test in `proof_c`, but pathological nearly-collinear cubic overlaps were not fuzzed in this run (mitigated by epsilon snapping + error return `ErrorKind::Validation` instead of panicking).
- **`[UNVERIFIED]` 10,000-Node Auto-Layout + Component Expansion Cost**: Our M1 GPU benchmark measured 1,000 composite nodes (`1.10–2.32 ms`), and M0 `rebuild_10k` tested flat rectangles; full 10,000-node nested component + auto-layout CPU `Scene::build` timing remains unverified until M1d implementation.

---

## 2. First-Principles Framing

1. **Reject General 2×2 Matrix Skew on Containers; Keep $SE(2)$ Node Geometry + `Affine2D` Evaluation**:
   - *Hidden premise*: "Adding rotation means replacing `x, y, width, height` with a free `2×3` affine matrix on every node."
   - *Why it fails*: Free 2×2 matrices introduce shear/non-uniform scale when rotating inside a scaled parent, making `corner_radius: [f32; 4]`, `stroke.width`, and `font_size` anisotropic and non-representable in the Inspector!
   - *Irreducible design*: Every node keeps `(x, y, width, height, rotation)` in parent points (`width, height >= 0.01`). Scaling a group/frame mutates descendants' `(x, y, width, height)` while preserving rigid angles. Thus every node's world transform is strictly **isometric ($SE(2)$: translation + rotation)**, preserving exact Euclidean SDF distances (`|∇d| == 1`), corner radii, stroke widths, and font sizes at any nesting depth!
2. **Reject Visible AppKit `NSTextView` Overlays for Canvas Text Editing**:
   - *Hidden premise*: "Inline text editing means floating a visible styled `<Input>` over the text node."
   - *Why it fails*: AppKit `NSTextView` cannot render rotated text clipped by a rotated rounded parent frame, linear-gradient glyph fills, text drop shadows, layer blurs, or `parley` subpixel metrics without a jarring visual jump on entry/exit.
   - *Irreducible design*: Separate **OS input method negotiation** (a `1×line_height pt` transparent `input()` sink at the caret) from **visual rendering & hit-testing** (`parley::PlainEditor` in `kyanbasu-core` + glyph/selection/caret rendering in `kyanbasu-render`).
3. **Preserve `Session::dispatch` & `Arc<Node>` Swap Undo Across All 8 Features**:
   - Every new feature—marquee selection, rotation drag, pen anchor editing, boolean ops, inline typing, image import, auto-layout reflow, component override—must compile down to deterministic `Document` `Arc<Node>` (plus immutable `Arc<AssetBlob>`) versions so `history::Entry::between` ([history.rs:42](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/history.rs:42)) continues to provide drift-free `O(changed)` undo/redo without custom inverse logic.

---

## 3. Render Architecture Proof & Major Architectural Options

### 3.1 Executed Render Architecture Proof (`/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/`)

Executed via `cargo test --release --offline --manifest-path /Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/Cargo.toml -- --nocapture --test-threads=1` on **Apple M4 Max (`wgpu::Backend::Metal`)** using `nsh-gpu = "=0.10.0"` / `wgpu 30.0.2`:

- **Sources**: [Cargo.toml](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/Cargo.toml), [src/proof.wgsl](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/src/proof.wgsl), [src/lib.rs](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/src/lib.rs).
- **Diagnostic PNGs**:
  - [proof_a_layer_blur_2x.png](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/out/proof_a_layer_blur_2x.png)
  - [proof_a_background_blur_2x.png](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/out/proof_a_background_blur_2x.png)
  - [proof_b_clip_analytic_sdf.png](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/out/proof_b_clip_analytic_sdf.png), [proof_b_clip_stencil_1x.png](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/out/proof_b_clip_stencil_1x.png), [proof_b_clip_stencil_msaa4x.png](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/out/proof_b_clip_stencil_msaa4x.png)
  - [proof_c_paths_msaa4x_unified.png](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/out/proof_c_paths_msaa4x_unified.png), [proof_c_paths_analytic_fringe_1x.png](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/out/proof_c_paths_analytic_fringe_1x.png), [proof_c_paths_raw_1x.png](/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/carbon/out/proof_c_paths_raw_1x.png)

| Proof Test | What Was Verified & Asserted on Offscreen Readback | Measured Timing (`1600×1200` Retina, 40-frame GPU-synced release runs) |
|---|---|---|
| **`lockfile_is_additions_only`** | Diffed resolved `Cargo.lock` against both root `Cargo.lock` and `ext/kyanbasu-native/Cargo.lock`: **0 existing crate versions changed**; 18 pure crate additions (`kurbo 0.13.2`, `linesweeper 0.5.0`, `lyon_tessellation 1.0.23`, `image 0.25.10`, etc.). | Build: `1.81 s` incremental release |
| **Proof (a): Layer Blur & Background Blur** (`proof_a_layer_blur_and_background_blur`) | Tested across `Rgba8Unorm` & `Bgra8Unorm` at `1.0x`, `1.6x`, `2.0x`. **Layer Blur (`8 pt`, $\sigma=4\text{ pt}$)**: padded subtree FBO `T_src -> T_ping -> T_pong`, 100% pixels satisfy premultiplied `rgb <= a`, total alpha energy conserved within `< 1.5%`, monotonic tail, halo at `-1.5σ`, zero at `-5σ`. **Background Blur (`12 pt`, $\sigma=6\text{ pt}$)**: cropped `copy_texture_to_texture` from `T_scene -> T_backdrop`, 2-pass blur, masked composite into `20°`-rotated `16 pt`-rounded frosted card + `#ffffff40` tint + sharp foreground badge on top; zero blur leak outside rotated rounded mask. | Included in 1,000-node composite below (`~0.15–0.30 ms` for 4 LayerBlurs + 1 BackgroundBlur) |
| **Proof (b): Rotated Frame Clipping** (`proof_b_rotated_frame_clipping_stencil_vs_sdf_and_1000_node_bench`) | `35°`-rotated `18 pt`-rounded outer frame + `-20°`-rotated `12 pt`-rounded nested inner frame. Asserted exact interior, rotated exterior `a == 0`, rounded corner `a == 0`, and nested intersection on all 3 modes. Measured intermediate AA alpha levels along rotated boundary: **`Stencil1x`: 0 levels**; **`StencilMsaa4x`: 2 levels**; **`AnalyticSdf`: 178 levels**. | 1,000 clipped rotated children across 50 rotated rounded frames: **`AnalyticSdf`: `339–748 µs` median** (1 draw call, no stencil tex) vs **`Stencil4xMSAA`: `333–942 µs` median** (150 pipeline/stencil switches + 4x Stencil8 tex) |
| **Proof (c): Tessellated Paths & AA** (`proof_c_tessellated_paths_msaa_resolve_vs_analytic_aa_and_1000_node_bench`) | `linesweeper` Bezier boolean `Difference` (circle minus `30°`-rotated square) + `kurbo::dash` + `lyon_tessellation` round-cap dashed cubic S-curve interleaved `SDF Card -> Path -> SDF Pill` in **one** pass. Curved-arc AA pixels: **`Raw1x`: 0**; **`Msaa4xUnified`: 107** (while SDF pill kept $\ge 15$ smooth `fwidth` AA levels); **`AnalyticFringe1x`: 111**. | 1,000 cubic-Bezier shapes: **`lyon` CPU tess `2.08 ms`** (`28k` verts / `26k` tris, zoom-independent) + **`4x MSAA+Resolve` GPU `497 µs` median (`921 µs` p95)** vs **`AnalyticFringe1x` CPU tess `3.06 ms`** (`76k` verts / `74k` tris, zoom-dependent!) + `1x` GPU `475 µs` median (`2.46 ms` p95) |
| **Full 1,000-Node M1 Composite** (`bench_1000_node_composite_m1_frame`) | `1600×1200` `Bgra8Unorm`: 750 rotated SDF shapes clipped to 30 rotated rounded frames + 245 Bezier paths @ 4x MSAA (`StoreOp::Discard` resolve to `T_scene`) + 4 offscreen `256×256` 2-pass LayerBlurs + 1 `360×280` cropped BackgroundBlur frosted card + final present. | **Median `1.10–2.32 ms`, p95 `2.04–2.48 ms`** (`< 30%` of `8.33 ms` 120 Hz budget) |

### 3.2 Options Matrix 1 & 2: Clipping & Vector Path Anti-Aliasing

| Decision | Option A | Option B | Option C | Recommendation & Reason |
|---|---|---|---|---|
| **Rotated Rounded Frame Clip** | **1x Hardware Stencil (`Stencil8`)**: Push/pop rotated mask quads with `discard` + `IncrementClamp`/`DecrementClamp`. *Cost*: **0 AA levels** (jagged stair-steps on rotated edges), breaks instanced batching into 3 draws/frame. *Wins when*: Axis-aligned pixel-art clips only. | **4x MSAA Hardware Stencil**: Same stencil stack on 4x MSAA color + `Stencil8`. *Cost*: Only **2–4 AA levels**, 150 pipeline switches per 50 frames, forces 4x MSAA even on pure-SDF scenes. *Wins when*: Arbitrary non-convex polygon clips dominate. | **Analytic SDF `ClipFrame` Storage Chain + Coarse Scissor AABB**: Fragment shader walks `parent` indices in `array<ClipFrame>` (`rounded_box` in pixel-scaled local space) + screen-AABB `set_scissor_rect`. *Strength*: **178 smooth AA levels**, **1 draw call**, zero stencil attachment, exact 4-corner radii. | **Option C (`Analytic SDF ClipFrame Chain`)**. (Reserve 4x MSAA stencil only if future M2 adds arbitrary boolean mask layers.) |
| **Vector Path Rendering & AA** | **1x Analytic AA Feather Skirt**: Extrude 1-px `coverage: 1→0` triangle skirt on CPU. *Cost*: **2.8× vertices**, **zoom-dependent** (must re-extrude on every pinch-zoom frame!), double-blends at acute concave corners. *Wins when*: Targets lack MSAA hardware. | **Unified 4x MSAA On-Tile (`StoreOp::Discard`) + `lyon_tessellation` + `linesweeper`**: World-space cached VBO/IBO drawn in the same 4x MSAA pass as SDF/glyphs/images, resolved on-tile in Apple Silicon SRAM. *Strength*: Zoom-independent VBO cache, `497 µs` GPU for 1,000 paths, exact painter's z-order, zero self-overlap seams. | **CPU `zeno` Mask Atlas**: Rasterize paths on CPU via `swash::zeno` into `R8Unorm` atlas. *Cost*: Re-rasterizes and thrashes atlas on zoom/resize/gradient fills; caps out on large paths. *Wins when*: Tiny monochrome icon glyphs only. | **Option B (`Unified 4x MSAA On-Tile Resolve + lyon + linesweeper`)**, dynamically dropping to `sample_count = 1` when a frame has zero `Vector` items in the display list! |

### 3.3 Options Matrix 3: Inline On-Canvas Text Editing (`parley` + macOS IME)

| Option | Core Mechanism | Key Strength | Real Cost / Risk | Winning Condition |
|---|---|---|---|---|
| **T1. Visible Native `<Input>` Overlay** | Mount a visible transparent-bg AppKit `NSTextView` (`<Input multiline>`) positioned over the text node's box; hide GPU text while editing. | Zero custom key/selection routing; native macOS context menu out of the box. | **Visually broken under rotation**, rotated rounded frame clips, linear gradient text fills, text shadows, and layer blurs; font/line-height metrics jump between TextKit 2 and `parley`. | Simple unrotated form editors with solid-color unclipped text only. |
| **T2. Raw `Canvas` `on_key_down` Only** | Handle printable characters, arrows, and Backspace directly from `Canvas` `KeyEvent`s in Rust without any native `Input`. | Pure Rust state; zero DOM/TSX overlay coordination. | **Breaks macOS IME completely**: no `NSTextInputClient`, so Japanese/Chinese/Korean composition (`markedText`), candidate windows, and dead-key accents (`Option+E`) do not work. | ASCII-only debug consoles. |
| **T3. Invisible `1-pt` Native `<Input>` IME Sink + `parley::PlainEditor` on GPU (Recommended)** | `Canvas` hosts a `1 × line_height pt` transparent `input()` (`opacity(0.02)`, `pointer_events(PointerEvents::None)`) positioned at the view-space transformed `PlainEditor::ime_cursor_area()` ([nsh-base-0.10.0/src/editor/view.rs:1661-1791](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-base-0.10.0/src/editor/view.rs:1661)); `Session` drives `parley::PlainEditor` and `CanvasRenderer` draws glyphs + rotated selection/preedit/caret on the GPU. | **100% WYSIWYG fidelity** under rotation, clips, gradients, shadows, and blurs **plus** genuine macOS AppKit IME candidate window placement at the live caret. | ~300 LOC in `canvas.rs` + `text.rs` to bridge UTF-16 `CompositionChange` / `sink_edit` deltas into `Command::EditText`. | **Design tools requiring both CJK/Japanese IME (`キャンバス`) and arbitrary rotated/styled canvas typography.** |

### 3.4 Options Matrix 4: Image Storage Format (Trade-offs & Recommendation — **User Decides**)

Regardless of on-disk container, **in-memory** `Document` should reference images by content-addressed `AssetId` (`"sha256:<64-hex>"`) pointing into an `Arc`-shared `AssetStore: BTreeMap<AssetId, Arc<ImageAsset>>` (`encoded_bytes`, `mime`, `width`, `height`). That decouples `kyanbasu-core`, undo/redo, `kyanbasu-render`, and MCP completely from disk serialization. For `.kyan` persistence on disk, three distinct shapes exist:

| Option | Core Mechanism | Key Strength | Real Cost / Risk | Winning Condition |
|---|---|---|---|---|
| **I1. Embedded Deduped `assets` Table in Single `.kyan` JSON** | Top-level `"assets": { "sha256:...": { "mime": "image/png", "width": W, "height": H, "data_base64": "..." } }` inside the single `.kyan` file. | **Single self-contained file**; preserves existing atomic sibling `NamedTempFile::persist` rename ([file.rs:74-82](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/file.rs:74)); zero broken links when moving/sharing `.kyan`; zero new crates (`base64 0.23.1` + `sha2 0.11.3` already locked). | ~33% Base64 size overhead; large photos bloat JSON parse/write time and `git diff` above ~20–50 MB. | **Single-file simplicity for typical UI/icon/mockup docs (`< 25 MB` of assets) with zero macOS bundle/Finder friction.** |
| **I2. `.kyan` Directory Package Bundle (`.kyan/document.json` + `.kyan/assets/<sha256>.<ext>`)** | `.kyan` is a directory registered as a macOS Document Package (`LSTypeIsPackage = true` in `apple-ship` `Info.plist`); `Save` writes missing immutable blobs once into `assets/` and atomically renames `document.json`. | **Zero Base64 bloat**; **incremental `O(1)` saves** (unchanged 20 MB images are never rewritten on `Cmd+S`!); `document.json` stays tiny & clean in `git diff`; zero new crates. | Appears as a folder on Linux/Windows or in CLI tools unaware of macOS packages; moving `.kyan` via raw `cp` without `-R` fails; initial Save-over-v1-file must replace a regular file with a directory. | **macOS-native apps (`apple-ship`) handling multi-megabyte screenshots/photos that save frequently and value clean Git diffs.** |
| **I3. Sidecar `<name>.kyan.assets/<sha256>.<ext>` Folder** | `.kyan` stays a plain regular JSON file; binary blobs live alongside it in `<stem>.kyan.assets/<sha256>.<ext>`. | `.kyan` remains a plain regular file for every CLI/editor AND git-diffable without package UTI rules; incremental blob writes. | **Fragile portability**: renaming or emailing `design.kyan` without `design.kyan.assets/` silently breaks every image reference. | Local-only developer workflows checked into a single Git repo where `.kyan` files are never moved standalone. |

> **Recommendation (for User Decision before M1c)**: Adopt the **content-addressed `AssetId` (`sha256:<hex>`) in-memory `AssetStore`**, and default to **Option I1 (Embedded Deduped `assets` Table in single `.kyan` v2, capped at `32 MiB` per asset / `128 MiB` per file)** for M1 unless multi-100 MB photo decks are a primary M1 workflow—in which case **Option I2 (`.kyan/` macOS Package Bundle)** strictly dominates Option I3 because Finder treats `.kyan` as one atomic file while keeping incremental zero-rewrite asset saves. *(Because `Document::open` can inspect `path.is_dir()` vs `path.is_file()`, supporting I1 and I2 shares 95% of `file.rs`!)*

### 3.5 Options Matrix 5 & 6: Auto Layout & Component Architecture

| Decision | Option A | Option B | Option C | Recommendation & Reason |
|---|---|---|---|---|
| **Auto Layout Solver** | **Bespoke Figma 1D Auto-Layout Solver in `kyanbasu-core` (~220 LOC)**: Pure Rust horizontal/vertical stack + wrap + `Fixed`/`Hug`/`Fill` sizing + `padding` + `gap` + `SpaceBetween` + `absolute` child pin. *Strength*: Zero external crate coupling; exact Figma semantics (e.g. rotated child AABB footprint in flow, `Hug` propagation with `parley` `AutoWidth`/`AutoHeight`). | **`taffy = "=0.16.1"` (`default-features = false, features = ["std", "taffy_tree", "flexbox"]`)**: Delegate to `taffy` CSS Flexbox. *Cost*: CSS Flexbox edge cases diverge from Figma (`flex-basis` vs `Fill`/`Hug` collapse when all children `Fill`, CSS margin/min-size quirks), and feature-unification hazard with `nsh-core` (§1.2 #3). | **TSX / JS Layout Computation**: Compute layout in JS and dispatch `update_node` patches. *Cost*: Violates Invariant 1 (headless Rust MCP/CLI would lack layout!). | **Option A (Pure Rust Figma 1D Auto-Layout Solver in `kyanbasu-core`)**. Simpler, faster (`< 80 µs` for 1,000 nodes), zero `taffy` feature-unification risk, and exact Figma `Fixed`/`Hug`/`Fill` rules. |
| **Components & Instances** | **Virtual Expansion During `Scene::build` (Normalized `ExpandedScene` Before Layout & Render)**: `Component` is a container node; `Instance { component_id, overrides: BTreeMap<SlotPath, InstanceOverride> }` stores only sparse overrides (`"title"`, `"card/cta/label"`). `Scene::build` expands instances (resolving overrides, then running Auto Layout & `parley` text sizing on the expanded tree!). *Strength*: Editing a Master updates 500 instances in `O(1)` mutation + `O(N)` snapshot build; undo of Master or Instance is 1 `Arc<Node>` swap; zero stale clone drift! | **Eager Materialized Child Clones + Propagation Hook**: `Instance` owns real cloned `NodeId`s in `Document.nodes`; editing Master diffs and mutates all instances in `Document::apply`. *Cost*: Structural changes (reordering/adding/grouping inside Master) or nested instances create combinatorial sync & override-merge bugs; bloats `Document.nodes` and `.kyan` files. | **Immutable Symbol Snapshots (Explicit "Push to Instances")**: Instances freeze a snapshot of Master until manually updated. *Cost*: Not live Figma components; surprises both users and agents. | **Option A (Sparse Path-Keyed `Instance` Overrides + Virtual Expansion in `Scene::build`, plus `Command::DetachInstance` to materialize real nodes on demand)**. |

---

## 4. Cross-Cutting M1 Architecture

### 4.1 Unified 2D Transform Model (`SE(2)` Node Storage + `Affine2D` World Algebra)

- **Schema Field**: Every `NodeInit` gains `#[serde(default)] pub rotation: f32` (degrees clockwise in `+y`-down coordinates; validated finite and normalized to `(-180.0, 180.0]`, where `-0.0` normalizes to `0.0`).
- **Local Pivot**: `(x, y)` remains the unrotated box top-left relative to the parent's unrotated origin `(0, 0)`. Rotation pivots around the node's local center $c_L = (x + \tfrac{w}{2},\; y + \tfrac{h}{2})$:
  $$M_{\text{local}}(x, y, w, h, \theta) = T(x + \tfrac{w}{2},\; y + \tfrac{h}{2}) \cdot R(\theta_{\text{rad}}) \cdot T(-\tfrac{w}{2},\; -\tfrac{h}{2})$$
  At $\theta = 0$, $M_{\text{local}}(u, v) = (x + u,\; y + v)$—100% bit-identical to M0.
- **World Transform Composition (`Scene::build`)**:
  - Ancestor state carries `world_from_parent: Affine2D` (`kurbo::Affine`) and accumulated `world_rotation_deg: f32`.
  - For node $n$: `world_from_local = a.world_from_parent * n.local_transform()`.
  - World center: $C_w = \text{world\_from\_local}(\tfrac{w}{2}, \tfrac{h}{2})$. World angle: $\Theta_w = a.\text{world\_rotation\_deg} + n.\text{rotation}$.
  - **Oriented Bounding Box (`Obb`)**: `Obb { center: Point, size: Size, rotation_deg: f32 }` with 4 world corners `world_from_local((0,0)), ((w,0)), ((w,h)), ((0,h))`.
  - **World `bounds: Rect` (`NodeInfo.bounds`)**: Tight world-space AABB enclosing the rotated geometry (4 rotated corners for boxes/frames/images/text; exact cubic Bezier tight world AABB `kurbo::Shape::bounding_box` for `Vector` paths; union of children's world `bounds` for `Group`).
- **Anchor-Preserving Single-Node Rotated Resize**:
  - When dragging resize handle $(h_x, h_y) \in \{-1, 0, 1\}^2$ on a single node with world rotation $\Theta_w$:
    1. Project world drag delta $\Delta_w$ onto node local axes $u = (\cos\Theta_w, \sin\Theta_w)$, $v = (-\sin\Theta_w, \cos\Theta_w)$: $\delta_u = \Delta_w \cdot u$, $\delta_v = \Delta_w \cdot v$.
    2. Compute new `(w', h')` (with Shift aspect lock if held, clamped $\ge 0.01$).
    3. Keep opposite anchor $(-h_x \tfrac{w}{2}, -h_y \tfrac{h}{2})$ fixed in world space: new world center shifts by $\Delta C_w = u \cdot \tfrac{h_x (w' - w)}{2} + v \cdot \tfrac{h_y (h' - h)}{2}$, then map $C_w' = C_w + \Delta C_w$ via $M_{\text{world}}(\text{parent})^{-1}$ back to parent-local center $c_L'$, giving $(x', y') = (c_L'.x - \tfrac{w'}{2},\; c_L'.y - \tfrac{h'}{2})$!
- **Selection Bounds, Handles & Export Bounds**:
  - `Overlay` upgrades `hover: Option<Obb>`, `selection_obb: Option<Obb>` (single selection uses rotated `Obb`; multi-selection $N \ge 2$ uses axis-aligned union AABB `Obb { rotation_deg: 0.0, .. }`), `handles: Vec<(Handle, Point)>` (8 resize handles + **`Handle::Rotate`** positioned `18.0 / camera.zoom` world points outside `Handle::Top` along the rotated outward normal), and `marquee: Option<Rect>`.
  - `export_png` with `Region::Node { id, padding }`: crops to the node subtree's **`visual_bounds` union** (including visible `DropShadow` and `LayerBlur` $3\sigma$ margins when `padding > 0`, or exact `NodeInfo.bounds + padding` consistently documented in `agent-api.md`), rendering the subtree with its world rotation intact against transparent `[0; 4]` background.

### 4.2 File-Format Versioning (`version: 2`) & Lossless M0 (`version: 1`) Migration

- **Envelope (`file.rs`)**:
  ```json
  {
    "format": "kyanbasu",
    "version": 2,
    "assets": {
      "sha256:e3b0c442...": { "mime": "image/png", "width": 512, "height": 512, "data_base64": "..." }
    },
    "document": { "id": "...", "name": "Untitled", "next_id": 12, "retired": [], "children": [...] }
  }
  ```
- **Migration Rules (`Document::open`)**:
  1. Parse `{ format, version, assets, document }`. Require `format == "kyanbasu"` and `matches!(version, 1 | 2)` (`version == 0 || version > 2` fails with `Validation { path: "version" }`).
  2. If `version == 1`: `migrate_v1_to_v2` rejects any `assets` key (v1 had none), recursively upgrades every node object (defaulting `rotation: 0.0`, `effects: []`, migrating v1 `shadow: Some(s)` seamlessly—keeping `shadow` deserializable as a backwards-compatible alias or normalized into `effects`), and sets `doc.version = 2` in memory.
  3. Saving always writes `version: 2` atomically via sibling `NamedTempFile` + `sync_all` + `persist` ([file.rs:74-82](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/file.rs:74)).
  4. All new M1b–M1d node fields use `#[serde(default, skip_serializing_if = "...")]` within `version: 2` so documents saved in M1a open in M1b/M1c/M1d without churning version numbers `2 → 3 → 4 → 5`.

### 4.3 Render Pass Structure (Scene, Offscreen Effect Passes, Overlay)

```
Frame Start: snapshot = session.snapshot() (wait-free ArcSwap::load_full)
│
├─► 1. Upload / Cache Check (keyed on snapshot.rev, Weak<DisplayList>, density, image/path caches)
│     • Update Glyph Atlas (R8Unorm, swash) & Image Texture Cache (Rgba8UnormSrgb, keyed by AssetId)
│     • Build/reuse tessellated Path VBO/IBO (keyed by (NodeId, node.rev))
│     • Upload shared Scene BindGroup 0: [CameraUniform, ShapeInstances, Brushes, Stops, ClipFrames]
│
├─► 2. Bottom-Up Offscreen Isolation & LayerBlur Passes (only for items with LayerBlur or isolated group opacity < 1)
│     • Render subtree into pooled padded FBO T_src (1x or 4x MSAA -> resolve T_src; padded by ceil(3*sigma_px)+2)
│     • If sigma_px > 16: optional 2^k bilinear downsample pass so effective sigma' in [4, 16]
│     • Horizontal Gaussian pass: T_src  ──► T_ping
│     • Vertical Gaussian pass:   T_ping ──► T_pong (retained in frame slot for parent pass composite)
│
├─► 3. Main Painter-Ordered Scene Pass(es)
│     • Target selection:
│         - If has_background_blur: pooled T_scene (1x, RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_SRC)
│         - Else:                   frame.target() directly
│     • Multisample selection:
│         - If has_vector_paths:    pooled T_msaa4 (sample_count=4, StoreOp::Discard) resolving to Target
│         - Else:                   1x direct to Target
│     • Single explicit PipelineLayout draws in exact painter's order:
│         SDF Shapes / Analytic Shadows / Blurred Text Shadow Quads / R8 Glyphs / RGBA Images / Lyon Paths / T_pong LayerBlurs
│     • At each BackgroundBlur item:
│         End current T_scene pass ─► copy_texture_to_texture(T_scene[padded_aabb] -> T_backdrop)
│         ─► 2-pass Gaussian blur (T_backdrop -> T_ping -> T_blur)
│         ─► Resume T_scene (LoadOp::Load): composite T_blur with rotated SDF/path mask + draw node fills/strokes
│     • If rendered to T_scene: present T_scene -> frame.target()
│
└─► 4. Overlay Pass (frame.target(), LoadOp::Load, sample_count=1)
      • Rotated OBB outlines (1 device px), marquee rect, 8 resize + 1 rotate handles,
        Pen anchors/handles/rubber-band preview, inline text selection + IME underline + rotated caret, Auto-Layout drop bar.
```

### 4.4 Inline Text Editing State vs Exclusive Control

- **State Placement**: `EditorState` holds `pub text_edit: Option<TextEditSession>` (`{ node_id: NodeId, anchor: usize, focus: usize, composing: Option<(usize, usize)>, initial_content: String }`), while `TextService` holds the live `parley::PlainEditor<[u8; 4]>` instance synchronized with `node_id`.
- **Undo Coalescing without Permanently Wedging `acquire()`**:
  - Typing characters inside `text_edit` updates the `Text` node's committed `content` live in `Document` (excluding uncommitted IME `compose` preedit bytes, which live only in `TextEditSession` / `RenderSnapshot` overlay & preedit run!) and coalesces consecutive edits on `node_id` into a single `"Edit text"` undo entry (via `text_edit.base_version: Version`, committed when `text_edit` closes—**without** holding `EditorState.gesture` open while idle!).
  - **What happens when an agent acquires control (`Session::acquire`)**:
    1. **If `text_edit` has active IME composition (`composing.is_some()`) or an active pointer selection drag (`input.dragging()`)**: `acquire()` returns `Err(Busy { gesture_label: "Edit text" })`—an external agent cannot rip focus mid-kana/pinyin conversion.
    2. **If `text_edit` is open and idle (`composing.is_none()`)**:
       - In-app Agent Panel `Send` dispatches `Command::EndTextEdit { commit: true }` before `agentSend` (just like `endScrub()` in `Agent.tsx` today).
       - For external MCP `begin_work` / CLI auto-acquire: `Session::acquire` injects `[Command::EndTextEdit { commit: true }, Command::SetControl(Controller::Agent(agent))]` atomically in one `apply_locked` transaction! All already-typed text is finalized as one undo entry, `text_edit` becomes `None`, the invisible `<Input>` sink flips to `readonly = true` / blurs, and the agent starts from a clean committed document!
  - **What happens when the user presses `Stop` (`Session::revoke`)**:
    - Any open agent gesture rolls back via `CancelGesture`; `SetControl(Controller::User)` also clears any agent-initiated `text_edit = None` (restoring `base_version` if uncommitted), clears transient keys/modifiers, and returns control to the user in one atomic publication.
  - **While `Controller::Agent(_)` owns control**: `lower_view` never enters `text_edit` (double-click on text only selects the node), and `Command::BeginTextEdit` / `EditText` from `Origin::Ui | Origin::Input` are rejected by `check_gate` with `AgentWorking`.

### 4.5 Performance Budgets (120 Hz ProMotion = `8.33 ms` Frame Budget)

| Stage | 1,000-Node Budget | 10,000-Node Budget | Evidence / Mechanism |
|---|---|---|---|
| `Session::dispatch` (1-node drag / scrub, excl. layout) | `≤ 0.25 ms` | `≤ 2.0 ms` | M0 `HashMap<NodeId, Arc<Node>>` clone + `Scene::build` (`architecture.md` §2.7). Swap `NodeStore` to `imbl` only if 10k bench exceeds `2.0 ms`. |
| Auto-Layout + Component Expansion (`Scene::build`) | `≤ 0.30 ms` | `≤ 2.0 ms` `[UNVERIFIED]` | Dirty-subtree memoization keyed on `(NodeId, node.rev, child_revs)` when `Document` grows $> 2,000$ nodes. |
| CPU Path Tessellation (`kurbo` + `lyon`) | `0.00 ms` cached (`≤ 2.2 ms` cold all 1,000) | `0.00 ms` cached (`≤ 2.5 µs` per edited path) | **Verified in `proof_c`**: 1,000 cubic-Bezier shapes tessellate cold in **`2.08 ms`** total (`2.08 µs`/path); cached per `(NodeId, node.rev)` across pan/zoom/rotate! |
| GPU Main Pass (SDF + Glyphs + Images + 4x MSAA Paths + Rotated SDF Clips) | `≤ 1.0 ms` | `≤ 3.5 ms` | **Verified in `proof_b` & `proof_c`**: 1,000 clipped rotated SDF shapes = **`0.34–0.75 ms`**; 1,000 4x MSAA paths = **`0.50 ms`**. Frustum culling skips off-viewport nodes before stream upload. |
| GPU Offscreen Blur Passes (4 LayerBlurs + 1 BackgroundBlur) | `≤ 1.5 ms` | `≤ 2.5 ms` | **Verified in composite bench**: full 1,000-node M1 frame with 5 blurs = **`1.10–2.32 ms` median (`2.48 ms` p95)**. Downsample FBO by $2^k$ whenever $\sigma_{\text{px}} > 16$ px. |
| Idle Power (`animating() == false`) | **`0.0 ms` (`0%` GPU)** | **`0.0 ms` (`0%` GPU)** | `CVDisplayLink` stops when idle; caret blink uses a 500 ms timer wake only while `text_edit.is_some()` and window focused (or solid caret in `nsh test`). |

### 4.6 Exact New Crate Pins & Lockfile Verification

Every existing locked crate in root `Cargo.lock` (391 crates) and `ext/kyanbasu-native/Cargo.lock` (368 crates)—including `nsh-* 0.10.0`, `nsh-dev =0.10.0`, `wgpu 30.0.2`, `parley 0.14.0`, `swash 0.2.11`, `etagere 0.3.1`, `png 0.18.1`, `rmcp =3.16.0`, `sha2 0.11.3`, `base64 0.23.1`, `imagesize 0.15.0`—**stays untouched**. Verified in `lockfile_is_additions_only` (`0` version changes across both lockfiles):

| Crate (Exact `=x.y.z` Pin) | Target Workspace Crate | Why Chosen & Exact Feature Configuration |
|---|---|---|
| `kurbo = { version = "=0.13.2", features = ["serde"] }` | `kyanbasu-core`, `kyanbasu-render` | Linebender's 2D curve & `Affine` algebra: `BezPath` SVG parsing/formatting, tight Bezier bounding boxes, winding/nearest hit-testing, and `kurbo::dash` dashed stroke expansion. Already in local cache; edition 2024 compatible (`rustc 1.100.1`). |
| `linesweeper = "=0.5.0"` | `kyanbasu-core` | Exact sweep-line boolean operations (`Union`, `Intersection`, `Difference`, `Xor`) directly on `kurbo::BezPath` cubic/quadratic curves without flattening curves into jagged polylines. Verified in `proof_c`. |
| `lyon_tessellation = "=1.0.23"` + `lyon_path = "=1.0.19"` | `kyanbasu-render` | Robust CPU triangle tessellation (`FillTessellator` with `EvenOdd`/`NonZero` + `StrokeTessellator` with `Butt`/`Round`/`Square` caps & `Miter`/`Round`/`Bevel` joins) with zero `wgpu` dependency. Verified `2.08 ms` for 1,000 Bezier paths. |
| `image = { version = "=0.25.10", default-features = false, features = ["png", "jpeg", "webp", "gif"] }` | `kyanbasu-core` (or `kyanbasu-render`) | Decodes PNG, JPEG (`zune-jpeg 0.5.17`), WebP (`image-webp 0.2.5`), and GIF (`gif 0.14.2`) to RGBA8 while reusing the **exact already-locked `png 0.18.1` and `bytemuck 1.25.2`**. `default-features = false` avoids `rayon`/`avif`/`exr`/`tiff` bloat. |
| `sha2 = "=0.11.3"`, `base64 = "=0.23.1"`, `imagesize = "=0.15.0"` | `kyanbasu-core` | **Already locked in both `Cargo.lock` files!** Used for `sha256:<hex>` content-addressed `AssetId`s, Base64 `.kyan` v2 asset serialization / MCP image payloads, and fast header dimension validation before full decode. |

*(Note: Auto Layout uses our pure ~220-LOC Figma 1D solver in `kyanbasu-core`, requiring **no** `taffy` dependency in `kyanbasu-core` and completely avoiding the `taffy` `flexbox_balance` feature-unification trap in §1.2 #3.)*

### 4.7 Phase Order Confirmation (`M1a → M1b → M1c → M1d`)

We **confirm** the user's 4-run order with two explicit architectural pull-ins into **M1a**:

```mermaid
flowchart LR
    M1a["M1a (This Run)<br/>• M0 debt N5/N6/N9 + proptest<br/>• File v2 + v1 migration<br/>• Rotation (SE2/Affine2D)<br/>• Analytic SDF rotated clip<br/>• Marquee, Align, Distribute, Group"]
    M1b["M1b (Run 2)<br/>• Shared PipelineLayout + 4x MSAA<br/>• Vector paths, Pen tool, Dashes<br/>• Boolean ops (linesweeper)<br/>• Inline text edit (parley + IME sink)"]
    M1c["M1c (Run 3)<br/>• Offscreen Effect DAG<br/>• LayerBlur & BackgroundBlur<br/>• Text Drop Shadows<br/>• Images & AssetStore"]
    M1d["M1d (Run 4)<br/>• Auto Layout (1D + Wrap + Hug/Fill)<br/>• Master Components & Instances<br/>• Path-keyed Overrides & Detach"]
    M1a --> M1b --> M1c --> M1d
```

- **Why this order wins**:
  1. **M1a** establishes `Affine2D` / `Obb`, `version: 2` `.kyan` migration, **Analytic SDF rotated frame clipping** (needed immediately so rotated `Frame { clip_content: true }` renders and hit-tests accurately in M1a!), and container grouping/multi-selection.
  2. **M1b** builds directly on M1a's `Affine2D` inverse transforms (Pen tool & inline text editing inside rotated frames/groups; boolean ops transforming multi-selected shapes into common parent space) and introduces the explicit shared `PipelineLayout` + conditional 4x MSAA pass.
  3. **M1c** wraps the complete set of M1a–M1b primitives (SDF shapes, groups, vector paths, text) in the pooled offscreen effect graph (`LayerBlur`, `BackgroundBlur`, `TextShadow`) and adds `AssetStore` + `Image` nodes/fills.
  4. **M1d** sits atop the finalized node & property schema: Auto Layout measures rotated OBB footprints, `parley` auto-sized text, and images; Components & Instances can override any M1a–M1c field (`content`, `fills`, `image`, `effects`, `visible`) and trigger Auto-Layout reflow automatically!

---

## 5. Feature-by-Feature Architecture (All Eight M1 Features)

Every M1 feature below obeys all four global rules:
1. **Single Mutation Path**: 100% of mutations enter `Session::dispatch` / `Session::dispatch_labeled` ([session.rs:347-361](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/session.rs:347)).
2. **Exclusive Control Gate**: Under `Controller::Agent(a)`, only `Origin::Agent { client }` with `client == a.id` can execute document or tool commands; user `Origin::Ui` is restricted to `Command::view_only()` and TSX disables controls via `canEdit()`, while user `Origin::Input` runs `lower_view` (hover, click-select, wheel/pinch pan/zoom). Under `Controller::User`, any agent write fails with `not_in_control` or `stopped_by_user`.
3. **Dual Entry Points**: Every feature provides both a **TSX / Canvas UI entry point** and an **MCP / CLI (`Kyanbasu --cli call ...`) entry point**, documented in `docs/agent-api.md`.
4. **Immutable Snapshot & `Arc<Node>` Swap Undo**: Renderer reads `Arc<RenderSnapshot>` only; undo/redo swaps `Arc<Node>` (and `Arc<ImageAsset>` map refs) with zero floating-point inverse drift.

---

### Feature 1: Rotation (M1a)

#### 1.1 Document / Schema Model
- Add `#[serde(default)] pub rotation: f32` to `NodeInit` ([model.rs:178](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/model.rs:178)) and `#[serde(skip_serializing_if = "Option::is_none")] pub rotation: Option<f32>` to `NodePatch` ([model.rs:238](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/model.rs:238)).
- **Units & Validation**: Degrees clockwise in `+y`-down coordinates. `NodeInit::validate` requires `self.rotation.is_finite()` and normalizes angles into `(-180.0, 180.0]` (`rem_euclid(360.0)` shifted, `-0.0 -> 0.0`) on patch/create so serialized `.kyan` JSON stays canonical.
- **Query Output (`NodeInfo`, [snapshot.rs:100](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/snapshot.rs:100))**: Keeps `bounds: Rect` (tight world AABB of the rotated geometry) and adds `world_rotation: f32` and `obb: Obb { center: Point, width: f64, height: f64, rotation: f32 }`.

#### 1.2 Session Commands & Exclusive-Control Gate
- Uses existing `Command::CreateNode { node: NodeInit { rotation, .. } }` and `Command::UpdateNode { id, patch: NodePatch { rotation: Some(deg), .. } }`, plus `Command::RotateSelection { delta_deg: f32, pivot: Option<Point> }` (convenience atomic batch command for rotating multi-selections around their shared world AABB center or an explicit world pivot).
- `Command::MoveNodes { preserve_world: true, .. }` ([document.rs:234-271](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/document.rs:234)) is upgraded from `n.props.x = origin.x - dest.x` to full $SE(2)$ reparenting: preserves `world_center` via `M_world(new_parent).inverse() * old_world_center` and sets `n.props.rotation = normalize_deg(old_world_rot - new_parent_world_rot)`.
- **Gate**: All three are document commands (`!view_only()`, `!editor_only()`), requiring active controller ownership and rejecting locked targets/ancestors with `ErrorKind::Locked`.

#### 1.3 Undo
- `UpdateNode` / `RotateSelection` / interactive `"Rotate"` gestures clone-on-write only touched `Arc<Node>` entries (`x`, `y`, `rotation`). `Entry::between` records `(id, before, after)` `Arc<Node>` pointers; `Undo`/`Redo` restores exact pre-rotation IEEE-754 floats with zero trigonometric accumulation drift.

#### 1.4 Rendering Approach
- **Shapes & Shadows (`scene.wgsl`, `stream.rs`)**: `Instance` adds `cos_sin: [f32; 2]` (`(cos Θ_w, sin Θ_w)`) and stores `center_half: [f32; 4]` in world points. `vs` rotates the padded local quad around `center_px` and passes unrotated `local_px` to `fs`, so `roundedBox`, `ellipse`, `boxShadow`, linear gradients, and inside/center/outside strokes work at any angle with analytic `fwidth` AA (proven in `proof_a` and `proof_b`).
- **Rotated Frame Clipping**: `Stream` uploads `Vec<ClipFrame>` (`center`, `half_size`, `cos_sin`, `parent`, `radii`) to `@group(0) @binding(4)`. Every clipped instance carries `clip_index: i32` + coarse screen-AABB `set_scissor_rect`. Fragment shader multiplies coverage by `eval_clip_chain(world_pt, clip_index)` (`178` smooth AA levels, 1 draw call in `proof_b`).
- **Rotated Text Glyphs (`atlas.rs`, `stream.rs`)**: When `Θ_w.abs() < 1e-4`, preserve M0's exact 4-bin subpixel horizontal snap (`round(origin)`). When `Θ_w.abs() >= 1e-4`, `Glyph` quads rotate around the text node's world origin by `(cos Θ_w, sin Θ_w)` using `bin = 0` linear-sampled masks without `round(origin)` snapping so baselines never stair-step during rotation drags.
- **Overlays**: `OUTLINE` instances gain `cos_sin` so hover and single-selection boxes rotate tightly with the node (`1 device px` SDF stroke).

#### 1.5 Hit-Testing & Interaction Design
- **CPU Hit-Testing (`snapshot.rs:464-519`)**:
  1. Check `Overlay.handles` first (`5.0 / zoom` radius for 8 resize handles + `Handle::Rotate` at `18.0 / zoom` outside `Handle::Top`, plus outer corner ring `6..14 pt` outside the 4 corners returning `Some(Handle::Rotate)`).
  2. Walk `display_list.iter().rev()`: reject if any ancestor in `item.clip_chain` fails `rounded_box(clip.inv_world * p) <= 0.0`, then transform `p` by `item.inv_world` into unrotated node-local `[0, w] × [0, h]` and run existing rounded-rect / ellipse / stroke containment!
- **Interactive Drag (`tools.rs`)**:
  - Pressing `Handle::Rotate` opens `BeginGesture { label: "Rotate" }`, freezing each target's initial `(world_center, local_rot, parent_inv_world)` and pivot $P_0$ (node `world_center` for single selection; `selection_bounds.center()` for multi-selection) plus start angle $\alpha_0 = \text{atan2}(p.y - P_0.y, p.x - P_0.x)$.
  - On `PointerMove`: $\Delta\theta = \text{deg}(\alpha - \alpha_0)$; if `modifiers.shift`, snap total angle (single) or $\Delta\theta$ (multi) to `15°` multiples. Orbit each target center around $P_0$ by $\Delta\theta$ and set `rotation = normalize_deg(start_rot + Δθ)`.
  - Resizing a rotated single node uses the anchor-preserving local-axis projection (§4.1); `CursorKind::Resize(h)` rotates the handle direction vector by `Θ_w` before picking `NsResize` / `NeswResize` / `EwResize` / `NwseResize`, and adds `CursorKind::Rotate` (mapped to `Cursor::Grab` / `Crosshair` in `canvas.rs`, as `nsh_core::Cursor` has fixed variants [canvas.rs:19-33](/Users/gaowanqiu/Develop/kyanbasu/ext/kyanbasu-native/src/canvas.rs:19)).
- **UI Entry Point**: Add `<Numeric label="Rotation" ... />` (`°`, alongside Radius/Opacity in `Inspector.tsx` `Layout` section) + `90° CW` / `Flip` quick action or Canvas `Handle::Rotate`.

#### 1.6 MCP Tool Surface, CLI & `docs/agent-api.md`
- `hit_test` output `Handle` enum gains `"rotate"`.
- `get_node` / `query_nodes` `NodeInfo` gains `rotation` (on node), `world_rotation`, and `obb`.
- `dispatch` supports `rotation` in `create_node` / `update_node` and `{"type": "rotate_selection", "delta_deg": 45, "pivot": {"x": 100, "y": 100}}` (usable identically via `Kyanbasu --cli call dispatch ...`). Documented in `docs/agent-api.md` §Conventions (clockwise degrees around local center) and §Commands.

#### 1.7 Tests
- Core: single & multi-node rotation math, `15°` Shift snap, anchor-preserving rotated resize on all 8 handles, nested rotated `Frame` hit-test & `move_nodes(preserve_world: true)`, undo/redo proptest with random rotations.
- Render: offscreen pixel assertions on `35°` rotated rounded rect, rotated gradient, rotated text ink inside `Obb`, and nested rotated rounded frame clip (`Rgba8Unorm` & `Bgra8Unorm` at `1x, 1.6x, 2x`).
- TSX (`App.test.tsx`) & Agent E2E: edit `Rotation` field in Inspector, undo, MCP `dispatch` rotated card + `hit_test` on rotated corner & `Handle::Rotate` + `export_png`.

#### 1.8 Risks
- **Risk**: `nsh_core::Cursor` lacks a custom SVG rotate cursor ([canvas.rs:19-33](/Users/gaowanqiu/Develop/kyanbasu/ext/kyanbasu-native/src/canvas.rs:19)). *Mitigation*: Map `CursorKind::Rotate` to `Cursor::Crosshair` (hover) / `Cursor::Grabbing` (active drag) and draw a clear blue stem + circle `Handle::Rotate` gizmo in the GPU overlay pass.

---

### Feature 2: Marquee + Multi-Selection Operations (Align, Distribute, Group / Ungroup) (M1a)

#### 2.1 Document / Schema Model
- Add `Group` variant to `Kind` and `NodeKind` ([model.rs:98, 119](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/model.rs:98)):
  ```rust
  NodeKind::Group {
      #[serde(default)]
      children: Vec<NodeId>,
  }
  ```
- **Group Invariants (`Document::validate` & `recompute_group_bounds`)**:
  - Like `Frame`, `Group` owns `children: Vec<NodeId>` (`!children.is_empty()`—an empty `Group` is automatically pruned when its last child is deleted or moved out!).
  - Unlike `Frame`, `Group` has **no** `fills`, `stroke`, `corner_radius`, or `clip_content` (`validate()` enforces `fills.is_empty() && stroke.is_none() && corner_radius == [0.; 4]`; `opacity`, `visible`, `locked`, `rotation`, and M1c `effects` apply to the group as a unit!).
  - Whenever descendants of a `Group` are added, moved, resized, rotated, or deleted inside `Document::apply`, `Document::sync_ancestor_groups` bottom-up recomputes each ancestor `Group`'s `(x, y, width, height)` in parent space from its children's local bounds (shifting direct children's `(x, y)` by `(-min_x, -min_y)` in the group's unrotated frame so children stay stationary in world space!).

#### 2.2 Session Commands & Exclusive-Control Gate
- Add undoable Document commands to `Command` ([command.rs:132](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/command.rs:132)):
  - `GroupNodes { id: Option<NodeId>, ids: Vec<NodeId>, name: Option<String> }`: Normalizes `ids` via `top_level(&ids)` (requiring $\ge 1$ unlocked nodes). Inserts the new `Group` at the **frontmost** selected sibling's parent & index (Figma standard), reparents `ids` into the group in relative paint order with `preserve_world: true`, fits group bounds, and selects the new group ID (returned in `DispatchOk.created_ids`).
  - `UngroupNodes { ids: Vec<NodeId> }`: Requires each id in `ids` to be an unlocked `Group`; splices its children back into the group's parent at the group's index with `preserve_world: true`, retires the group ID, and updates selection to the released children.
  - `AlignNodes { ids: Vec<NodeId>, axis: AlignAxis /* Left | HorizontalCenter | Right | Top | VerticalCenter | Bottom */ }`: Operates on `top_level(&ids)` using world `bounds` (`Rect`):
    - If `top_level.len() >= 2`: aligns each node's world AABB edge/center to the selection union AABB's edge/center.
    - If `top_level.len() == 1` and node has a `Frame` parent: aligns relative to parent `Frame`'s `[0, width] × [0, height]`!
  - `DistributeNodes { ids: Vec<NodeId>, axis: DistributeAxis /* Horizontal | Vertical */, spacing: Option<f64> }`: Requires `top_level.len() >= 3` (or `>= 2` when explicit `spacing: Some(gap)` is supplied!). Sorts targets by world AABB center along `axis` and spaces equal gaps between world AABBs (or exact `gap` pt when `spacing` is set), mapping world deltas back into each node's parent local space via `parent_inv_world`.
- **Gate**: All four are document commands gated by active controller ownership; `SetLayerExpanded` ([session.rs:256-267](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/session.rs:256)) is broadened to allow expanding both `Frame` and `Group` (and M1d `Component`). While an agent holds control, user `Origin::Input` `lower_view` supports click + Shift-toggle selection ([tools.rs:115-126](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/tools.rs:115)) and can optionally allow view-only marquee selection (`BeginGesture` is NOT opened in `lower_view`; transient `viewer_marquee` or simple click-select stays clean—keeping `lower_view` drag-free avoids conflicting with `state.input`).

#### 2.3 Undo
- `GroupNodes`, `UngroupNodes`, `AlignNodes`, and `DistributeNodes` mutate only `Document.nodes` and `Document.roots` (plus `retired` for ungrouped group IDs, which `Entry::restore` already un-retires on undo at [history.rs:74](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/history.rs:74)!). One batch = one `Entry` swap.
- Marquee selection only updates `EditorState.selection` (editor-only, not in undo history, matching M0 §1).

#### 2.4 Rendering Approach
- `Group` itself emits **zero** shape instances when `opacity == 1.0` and `effects.is_empty()`; its children inherit accumulated `opacity`, `world_from_local`, `clip_chain`, `visible`, and `locked`. (When `Group` has `opacity < 1.0` with >1 child or `LayerBlur` in M1c, it renders into a group isolation FBO so overlapping children composite once at group opacity instead of double-blending!)
- `Overlay` adds `pub marquee: Option<Rect>`: rendered in the overlay pass as a semi-transparent blue fill (`rgba(20, 125, 255, 0.10)`) with a `1 device px` solid blue border (`#147dffff`).

#### 2.5 Hit-Testing & Interaction Design
- **Container Hit Semantics (`snapshot.rs`)**: Since `Group` has no background fill, clicking empty space inside a `Group`'s bounding box falls through; hitting a child inside a `Group` selects the **topmost unselected ancestor `Group`** on single-click, whereas **`Cmd`-click (`modifiers.meta`) or double-click (`clicks >= 2`)** drills directly into the child node (standard Figma group drill-down!).
- **Marquee Drag (`tools.rs:337`)**:
  - In `Tool::Select`, pressing `PointerDown` on empty canvas (or anywhere with `Action::Marquee { initial_selection,additive: modifiers.shift, rect: None }`) no longer returns early!
  - Without `Shift`, clears selection on down; on `PointerMove`, computes world `rect` between `start_world` and `curr_world`, sets `overlay.marquee = Some(rect)`, and live-selects all visible, unlocked top-level selectable nodes (children of frames whose frame itself is NOT completely enclosed by `rect`, or root nodes/groups) whose world OBB/geometry **intersects** `rect` (`Alt` held switches to strict containment!).
  - Notice: Marquee does **not** open a document `BeginGesture` (or opens an editor-only drag in `InputState.drag` without pushing undo history); `Escape` or `PointerCancel` restores `initial_selection` and clears `marquee`.
- **Shortcuts & UI Entry Points**:
  - Keyboard (`menu.ts` + `canvas.rs`): `Cmd+G` → `GroupNodes`, `Cmd+Shift+G` → `UngroupNodes`, `Cmd+A` → select all visible unlocked siblings/roots, `Cmd+D` → `DuplicateNodes`.
  - Inspector (`Inspector.tsx`): Top of `Inspector` when `nodes().length >= 2` (or `nodes().length === 1` inside a Frame) shows compact **6-icon Align row** (`Align left`, `Align horizontal centers`, `Align right`, `Align top`, `Align vertical centers`, `Align bottom`) + **2-icon Distribute row** (`Distribute horizontally`, `Distribute vertically`) + **Group / Ungroup** buttons. `Layers.tsx` renders `Group` disclosure chevrons just like `Frame`.

#### 2.6 MCP Tool Surface, CLI & `docs/agent-api.md`
- `dispatch` exposes `group_nodes`, `ungroup_nodes`, `align_nodes`, and `distribute_nodes` with full `schemars` JSON Schema; `simulate_input` drives marquee drag-selection in view points; `query_nodes` accepts `kind: "group"`. All documented in `docs/agent-api.md`.

#### 2.7 Tests
- Core: `group_nodes` / `ungroup_nodes` world-position & rotation preservation across nested rotated frames, auto-deletion of empty groups when children are deleted, `align_nodes` (6 modes, single-in-frame + multi-node rotated OBB AABBs), `distribute_nodes` (equal gap + explicit spacing), marquee intersection vs frame-enclosure rules, undo/redo proptest extended with group/ungroup/align/reparent.
- Render: marquee overlay fill + 1-px border pixel check (`overlays: true` vs `false`).
- TSX (`App.test.tsx`) & Agent E2E: multi-select 3 nodes, press Align Top & Distribute Horizontally, press Group/Ungroup, verify Inspector & Layers tree & Undo.

#### 2.8 Risks
- **Risk**: Selecting both a `Frame` and its child during marquee drag causes double-move on subsequent drag. *Mitigation*: Marquee candidate collection and `Transform` target building both normalize through `doc.top_level(&ids)` ([document.rs:128](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/document.rs:128)).

---

### Feature 3: Pen Tool & Vector Paths (incl. Dashed Strokes & Boolean Ops) (M1b)

#### 3.1 Document / Schema Model
- **New `NodeKind::Vector`**:
  ```rust
  #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
  #[serde(rename_all = "snake_case")]
  pub enum FillRule { #[default] NonZero, EvenOdd }

  #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
  #[serde(rename_all = "snake_case")]
  pub enum StrokeCap { #[default] Butt, Round, Square }

  #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
  #[serde(rename_all = "snake_case")]
  pub enum StrokeJoin { #[default] Miter, Round, Bevel }

  // Added to NodeKind:
  Vector {
      /// Normalized SVG path data in node-local [0..width, 0..height] points (parsed/validated via kurbo::BezPath).
      path_data: String,
      #[serde(default)]
      fill_rule: FillRule,
  }
  ```
- **Why SVG `path_data: String` (backed by validated `kurbo::BezPath`)**:
  - Compact in `.kyan` JSON, **10× easier and less token-heavy for LLM agents (Claude / Codex)** to author and inspect (`"M 0 20 C 0 8 8 0 20 0 L 80 0 Z"`) than verbose JSON verb arrays, while `NodeInit::validate` parses `BezPath::from_svg(&path_data)` to enforce finite coordinates, valid verbs (`M, L, Q, C, Z`), and non-degenerate bounds!
  - Normalization rule: on commit (or `normalize: true` default in `CreateNode` / Pen commit / `BooleanOp`), translate path coordinates so tight local curve bbox min is `(0, 0)`, add `(min_x, min_y)` rotated into parent space to `(node.x, node.y)`, and set `(node.width, node.height) = (bbox.width().max(0.01), bbox.height().max(0.01))`. Resizing the `Vector` node's `(width, height)` scales `BezPath` coordinates proportionally!
- **Dashed Strokes, Caps & Joins on `Stroke` ([model.rs:63](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/model.rs:63))**:
  - Extend `Stroke` with `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub dashes: Vec<f32>`, `#[serde(default)] pub dash_offset: f32`, `#[serde(default)] pub cap: StrokeCap`, `#[serde(default)] pub join: StrokeJoin` (all defaulting to solid `[]`, `0.0`, `Butt`, `Miter` so M0 v1 files & commands stay 100% compatible!).
  - Dashed strokes work on **`Vector`, `Rectangle`, `Frame`, and `Ellipse`** alike (by converting rounded-rect / ellipse contour to `kurbo::BezPath` when `!stroke.dashes.is_empty()`, while keeping the ultra-fast analytic SDF stroke path when `stroke.dashes.is_empty()`)!
  - Validation: `dashes.len() <= 16`, every dash `>= 0.0` and finite, and if `!dashes.is_empty()`, `dashes.iter().copied().sum::<f32>() >= 0.1`.

#### 3.2 Session Commands & Exclusive-Control Gate
- Add `Tool::Pen` (`"pen"`, shortcut `P`) to `Tool` ([command.rs:39](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/command.rs:39)).
- Extend `NodePatch` with `path_data: Option<String>`, `fill_rule: Option<FillRule>`, and `PaintEdit` ([paint_edit.rs:16](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/paint_edit.rs:16)) with `StrokeDashes(Vec<f32>)`, `StrokeDashOffset(f32)`, `StrokeCap(StrokeCap)`, `StrokeJoin(StrokeJoin)`.
- Add `Command::BooleanOp { id: Option<NodeId>, ids: Vec<NodeId>, op: BooleanKind /* Union | Subtract | Intersect | Exclude */ }`:
  - Requires `ids.len() >= 2` unlocked convertible nodes (`Rectangle`, `Ellipse`, `Vector`, or `Frame` outline).
  - Converts each operand's geometry (including corner radii and world transform!) into a closed `kurbo::BezPath` in the target parent's local coordinate space.
  - Fold-applies `linesweeper::binary_op(&acc, &next, linesweeper::FillRule::NonZero, map_op(op))` in order (`Subtract` = first node minus union of remaining nodes, matching Figma!).
  - Creates a new `NodeKind::Vector { path_data, fill_rule: FillRule::EvenOdd }` inheriting the bottom/first operand's fills/stroke/effects at the frontmost operand's sibling slot, deletes/retires the consumed `ids`, and selects the resulting `Vector` node!
- Add `Command::FlattenToVector { ids: Vec<NodeId> }` (converts `Rectangle`/`Ellipse` into editable `Vector` paths).
- **Gate**: All mutations require active controller ownership; `Tool::Pen` cannot be selected by a user while an agent controls (`SetTool` is `!view_only()`).

#### 3.3 Undo
- `BooleanOp` replaces `ids` with one new `Arc<Node>` (`Vector`) in one atomic transaction; `Undo` restores all original `Rectangle`/`Ellipse`/`Vector` `Arc<Node>` instances and un-retires their IDs via `Entry::restore`.
- Interactive `Tool::Pen` path construction holds uncommitted draft anchors in `EditorState.pen_draft: Option<PenDraft>` (rendered live in `Overlay` + preview!) or inside a single `"Draw path"` gesture so pressing `Enter` / `Escape` or clicking the start anchor to close produces **one** undo entry! Double-clicking an existing `Vector` node enters **Vector Vertex Edit mode** (`EditorState.vector_edit: Option<VectorEditState>`), where dragging an anchor or cubic control handle wraps `BeginGesture { label: "Edit path" } .. CommitGesture`.

#### 3.4 Rendering Approach
- **Tessellation Cache (`kyanbasu-render/src/path.rs`)**:
  - Keyed by `(NodeId, node.rev)` (world-scale-independent!).
  - Fill: `lyon_tessellation::FillTessellator` (`tolerance = 0.12 pt`, `FillRule::NonZero | EvenOdd`). For `StrokeAlign::Inside` / `Outside` on closed `Vector` paths: compute signed stroke offset or boolean clip (`Inside` = intersect stroke mesh or clip to fill; `Center` = direct `StrokeTessellator`, default for open paths).
  - Dashed Stroke: `kurbo::dash(bez.iter(), offset, &dashes)` → `lyon_tessellation::StrokeTessellator` with `cap` and `join`.
  - Linear gradients & multiple fills on `Vector`: vertex shader passes `local_uv = (local_pt / node_size)` to `fs_path`, which calls the **exact same `paint(first + j, local_pt, size)` brush/stop storage-buffer evaluator** as `scene.wgsl`!
- **Unified 4x MSAA Pass**: When `stream.has_paths` is true, `SceneRenderer` binds a pooled `sample_count = 4` MSAA color attachment (`StoreOp::Discard`) resolving into `target` (or `T_scene`), switching seamlessly between `shape_pipeline_4x` and `path_pipeline_4x` under the shared `PipelineLayout` while preserving exact painter's z-order (`proof_c`: `497 µs` for 1,000 paths).

#### 3.5 Hit-Testing & Interaction Design
- **CPU Path Hit-Testing**: Transform world point `p` into node-local space via `inv_world`.
  - If `!node.fills.is_empty()` and path is closed: check winding number via `kurbo::Shape::winding(&bez, local_pt)` against `FillRule::NonZero` (`!= 0`) or `EvenOdd` (`% 2 != 0`).
  - Stroke hit: check `kurbo::ParamCurveNearest` distance to flattened/cubic segments `<= (stroke_width / 2.0).max(4.0 / camera.zoom)` (so thin/unfilled open strokes remain easy to click at any zoom!).
- **Pen Tool (`P`) UX**:
  - Click places corner anchor (`LineTo`); click-and-drag pulls symmetric cubic Bezier handles (`CurveTo`); `Alt`-drag breaks tangent symmetry; clicking first anchor (within `6 pt` view radius) closes subpath (`ClosePath`) and commits; `Enter` or `Escape` commits open path (with default `1.5 pt` `#171717ff` center stroke if <3 non-collinear points) and switches back to `Tool::Select`.
- **UI Entry Points**: Toolbar adds **Pen (`P`)** icon button and (when $\ge 2$ shapes selected) **Boolean Ops** menu/buttons (`Union`, `Subtract`, `Intersect`, `Exclude`). Inspector `Outline` section adds **Dash / Gap** numeric fields + **Cap** (`Butt`/`Round`/`Square`) & **Join** (`Miter`/`Round`/`Bevel`) choices; `Vector` selection shows **Fill Rule** (`NonZero`/`EvenOdd`).

#### 3.6 MCP Tool Surface, CLI & `docs/agent-api.md`
- `dispatch` supports `kind: "vector"` (`path_data`, `fill_rule`), dashed/cap/join fields on `stroke` and `edit_paint`, `boolean_op`, `flatten_to_vector`, and `set_tool: "pen"`. `simulate_input` can drive Pen clicks/drags. Full SVG `path_data` & boolean op examples added to `docs/agent-api.md`.

#### 3.7 Tests
- Core: SVG `path_data` validation & rejection of malformed/NaN paths, `kurbo::winding` hit-testing (`EvenOdd` hole clicks pass through!), `BooleanOp` (`Union`, `Subtract`, `Intersect`, `Exclude`) on rotated rects/ellipses/vectors, Pen tool click + drag cubic creation & close, undo/redo round-trip.
- Render: offscreen 4x MSAA pixel assertions for `EvenOdd` hole transparency, boolean `Subtract` crescent, dashed stroke ink/gap alternation, round/square caps, rotated frame clipping of vector paths, and z-order interleaving with SDF/text.
- TSX & Agent E2E: select Pen tool, configure stroke dashes/caps in Inspector, run `boolean_op` via UI and MCP `dispatch`, export PNG and verify cutout pixels.

#### 3.8 Risks
- **Risk**: `[UNVERIFIED]` `linesweeper::binary_op` returning an error on degenerate zero-area or self-tangent input paths. *Mitigation*: Pre-clean zero-length segments (`< 1e-4 pt`), catch `linesweeper::Error` cleanly, and return `DispatchError::invalid("boolean_op", err.to_string())` (atomic rollback, zero panic).

---

### Feature 4: Inline On-Canvas Text Editing (`parley`, macOS IME) (M1b)

#### 4.1 Document / Schema Model
- Persistent `NodeKind::Text` schema in `.kyan` needs **no breaking changes** (`content`, `font_family`, `font_size`, `font_weight`, `line_height`, `letter_spacing`, `align`, `sizing`).
- Transient editor state in `EditorState` (`#[serde(skip)]` internal driver in `TextService`, serializable summary in `EditorState`):
  ```rust
  #[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
  pub struct TextEditInfo {
      pub id: NodeId,
      /// Byte offsets into committed + preedit buffer (always UTF-8 char boundaries).
      pub selection: [usize; 2], // [anchor, focus]
      pub preedit: Option<PreeditInfo>,
  }
  #[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
  pub struct PreeditInfo {
      pub range: [usize; 2],
      pub text: String,
  }
  ```
- `Overlay` gains:
  ```rust
  pub text_caret: Option<Obb>,          // rotated 1.5-pt wide caret quad
  pub text_selections: Vec<Obb>,        // rotated per-line selection highlight quads
  pub text_preedit_underline: Vec<Obb>, // 1-pt underline under active IME composition
  pub ime_spot: Option<Rect>,           // view-space rect for the invisible 1-pt <Input> sink
  ```

#### 4.2 Session Commands & Exclusive-Control Gate
- Add editor/text-session commands to `Command`:
  - `BeginTextEdit { id: NodeId, select_all: bool }`
  - `EditText { op: TextEditOp }` where `TextEditOp` covers:
    - `ReplaceSelection { text: String }` / `SinkDelta { utf16_range: Option<[usize; 2]>, text: String }`
    - `SetComposition { text: String, cursor_utf8: Option<[usize; 2]> }` / `ClearComposition` / `CommitComposition`
    - `MoveCursor { motion: TextMotion /* Left|Right|Up|Down|WordLeft|WordRight|LineStart|LineEnd|DocStart|DocEnd */, extend: bool }`
    - `DeleteBackward { word: bool }` / `DeleteForward { word: bool }` / `SelectAll`
    - `PointerSelect { x: f64, y: f64, clicks: u32, extend: bool }` (in world points, mapped into text-local `(lx, ly)` via `inv_world`!)
  - `EndTextEdit { commit: bool }` (`commit: false` on `Escape` reverts `NodeKind::Text.content` to the pre-session `base_version`!)
- **Gate & Control Transitions** (as detailed in §4.4):
  - None of `BeginTextEdit` / `EditText` / `EndTextEdit` are `view_only()`. A read-only user cannot open or drive inline text editing while an agent controls.
  - When an agent calls `begin_work` (`Session::acquire`) while user `text_edit` is open: returns `Busy` if `preedit.is_some()`, otherwise atomically commits `EndTextEdit { commit: true }` + `SetControl(Agent)` in one publication.
  - When the user clicks `Stop` (`Session::revoke`): cancels any open agent gesture/text_edit and returns `Controller::User`.

#### 4.3 Undo
- `BeginTextEdit` records `text_edit_base: Version` (`Arc<Document>` pointer at entry).
- Each committed `EditText` mutation updates `NodeKind::Text.content` in `draft.version.doc` immediately (so `AutoWidth`/`AutoHeight` box bounds, Inspector `Content` field, and Auto Layout in M1d reflow live on every keystroke!), while **deferring** pushing `Entry::between(&text_edit_base, &draft.version, "Edit text", origin)` until `EndTextEdit { commit: true }` (or before any unrelated document command / `Undo` / `Save` / `acquire`).
- Pressing `Cmd+Z` while `text_edit` is open commits the current typing run and undoes it (or steps `PlainEditor` undo, then exits on empty); `EndTextEdit { commit: false }` restores `text_edit_base` (`0` history entries pushed; if the text node was freshly created by `Tool::Text` and left empty `""`, deletes/retires the empty text node cleanly!).

#### 4.4 Rendering Approach
- While `text_edit` targets `node_id`, `Scene::build` obtains the `TextLayout` directly from `TextService`'s active `parley::PlainEditor` (whose `raw_text()` includes any in-progress IME preedit string so preedit glyphs render inline with identical shaping, font fallback, rotation, clip, and fill!).
- `PlainEditor::selection_geometry()` ([parley-0.14.0/src/editing/editor.rs:805](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/parley-0.14.0/src/editing/editor.rs:805)), `cursor_geometry(1.5)` (`:832`), and `ime_cursor_area()` (`:842`) are transformed by the text node's `world_from_local` into rotated `Obb` quads in `RenderSnapshot.overlay` and drawn in the GPU overlay pass (`rgba(20, 125, 255, 0.28)` selection highlight, `#147dffff` caret, and 1-pt preedit underline).

#### 4.5 Hit-Testing & Interaction Design (Native IME Sink in `Canvas`)
- **Entering Inline Edit**:
  1. Double-clicking (`clicks == 2`) an unlocked `Text` node in `Tool::Select` (places caret at clicked cluster via `PlainEditorDriver::move_to_point(lx, ly)`).
  2. Clicking with `Tool::Text` on empty/frame space (creates `Text` node with `content: ""` instead of M0's static `"Text"`, immediately opens `BeginTextEdit`, and focuses the IME sink!).
  3. Pressing `Enter` with 1 unlocked `Text` node selected (`select_all: true`).
- **Native Invisible `1-pt` `<Input>` Sink (`ext/kyanbasu-native/src/canvas.rs`)**:
  - Wrap `gpu_view()` in `view().relative().flex_1().child(gpu_view().inset_0()...).child(when(is_editing_text, ime_sink))`.
  - `ime_sink` mounts `input().focusable(true).absolute().left(ime_x).top(ime_y).w(px(1.0)).h(ime_h).pointer_events(PointerEvents::None).opacity(0.02).caret(false).multiline(true).scrollbar(false).auto_correct(false).auto_capitalize(AutoCapitalize::None).paste_behavior(PasteBehavior::Report)` (exact proven recipe from [nsh-base-0.10.0/src/editor/view.rs:1727-1791](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-base-0.10.0/src/editor/view.rs:1727)).
  - While `is_editing_text()` is true, `Canvas` suppresses single-letter tool hotkeys (`v, f, r, o, t, p, h, space, backspace, delete`) in `capture_keys` so typing `"for"` or pressing `Space`/`Backspace` goes straight to `ime_sink`!
  - `ime_sink` forwards:
    - `EventKind::CompositionChange` → `Command::EditText { SetComposition / CommitComposition }` (converting UTF-16 offsets to UTF-8 via `utf16_to_byte`, [sink_text.rs:141](/Users/gaowanqiu/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae/nsh-base-0.10.0/src/sink_text.rs:141)).
    - `on_change` / `on_paste` → `Command::EditText { ReplaceSelection }`.
    - `on_key_press` (`ArrowLeft/Right/Up/Down`, `Home/End`, `Backspace/Delete`, `Escape` → `EndTextEdit { commit: !escape }`, `Cmd+Return` → `EndTextEdit { commit: true }`).
  - Clicking on the edited text node positions caret (`clicks == 1`), selects word (`clicks == 2`, `select_word_at_point`), or selects line (`clicks >= 3`, `select_line_at_point`), and dragging extends selection (`extend_selection_to_point`). Clicking **outside** the edited text node commits `EndTextEdit { commit: true }` and processes the click normally!

#### 4.6 MCP Tool Surface, CLI & `docs/agent-api.md`
- Deterministic agent text edits keep using `update_node { id, patch: { content: "..." } }`.
- `get_editor_state` exposes `text_edit: null | TextEditInfo`, and `dispatch` / `simulate_input` can drive `begin_text_edit`, `edit_text` (including IME `set_composition`!), and `end_text_edit` for deterministic headless tests without AppKit. Documented in `docs/agent-api.md`.

#### 4.7 Tests
- Core: `PlainEditor` Latin + Japanese (`キャンバス`) + RTL Hebrew cursor movement, word/line selection at rotated points, IME `SetComposition` → update → `CommitComposition` vs `ClearComposition`, `AutoWidth`/`AutoHeight` live box resize during typing, single-entry undo coalescing, `Escape` rollback, and `Session::acquire` auto-commit when idle vs `Busy` during active IME composition.
- Render: offscreen pixel tests verifying rotated caret, multi-line selection highlight boxes, and IME preedit underline (`overlays: true` vs omitted in `export_png`).
- TSX (`App.test.tsx`) & Agent E2E: enter inline edit, type Latin & CJK strings, commit, verify Inspector `Content` sync and single-step Undo.

#### 4.8 Risks
- **Risk**: `[UNVERIFIED]` Focus Ping-Pong between `Canvas` (`gpu_view`) and `ime_sink` (`input`) when clicking inside the text node on macOS. *Mitigation*: `ime_sink` uses `pointer_events(PointerEvents::None)`, and when `Session` publishes `text_edit.is_some()` while `Controller::User` is active, a reactive effect in `canvas.rs` calls `ime_ref.focus()` so AppKit `firstResponder` returns to `ime_sink` after a canvas mouse-down caret placement.

---

### Feature 5: Layer Blur, Background Blur (Offscreen Effect Graph) & Text Shadows (M1c)

#### 5.1 Document / Schema Model
- **Unified `effects: Vec<Effect>` Stack + Backward-Compatible `shadow`**:
  ```rust
  #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
  #[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
  pub enum Effect {
      DropShadow(DropShadow),
      LayerBlur {
          radius: f32, // blur diameter in points (sigma = radius * 0.5), >= 0.0, <= 256.0
          #[serde(default = "yes")]
          visible: bool,
      },
      BackgroundBlur {
          radius: f32, // >= 0.0, <= 256.0
          #[serde(default = "yes")]
          visible: bool,
      },
  }
  ```
- **Compatibility with M0 `shadow: Option<DropShadow>`**:
  - Keep `shadow: Option<DropShadow>` accepted on `NodeInit` and `NodePatch` (deserializing/syncing with the first `Effect::DropShadow` in `effects`, or lift the `!matches!(self.kind, NodeKind::Text { .. })` restriction at [model.rs:416](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/model.rs:416)!) **AND** add `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub effects: Vec<Effect>` (or dedicated `layer_blur: Option<BlurEffect>`, `background_blur: Option<BlurEffect>` alongside `shadow: Option<DropShadow>`).
  - *Cleanest minimal schema*: Allow `shadow: Option<DropShadow>` on **ALL** node kinds (**including `Text`, `Vector`, `Group`, `Image`**!) AND add `layer_blur: Option<Blur>` + `background_blur: Option<Blur>` (`Blur { radius: f32, visible: bool }`)—OR `effects: Vec<Effect>` with `shadow` alias. Keeping `shadow` + `layer_blur` + `background_blur` (or `effects` + `shadow` sync) preserves **100% of M0's `Inspector.tsx` `editPaint({ shadow_* })` and MCP `create_node` payloads untouched** while lifting the M0 `Text` shadow ban!
  - Validation: `0.0 <= radius <= 256.0`, finite; `BackgroundBlur` rejected on `Group` (groups have no geometry mask of their own; allowed on `Frame`, `Rectangle`, `Ellipse`, `Vector`, `Component`, `Instance`).

#### 5.2 Session Commands & Exclusive-Control Gate
- Extend `NodePatch` with `layer_blur: Option<Option<Blur>>` and `background_blur: Option<Option<Blur>>` (using `nullable`, [model.rs:231](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/model.rs:231)), and extend `PaintEdit` ([paint_edit.rs:16](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/paint_edit.rs:16)) with:
  - `LayerBlurVisible(bool)`, `LayerBlurRadius(f32)`
  - `BackgroundBlurVisible(bool)`, `BackgroundBlurRadius(f32)`
- Lift the `!matches!(self.kind, NodeKind::Text { .. })` error in `NodeInit::validate` ([model.rs:416](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/model.rs:416)) so `edit_paint` `shadow_*` and `patch.shadow` work on `Text`, `Vector`, `Group`, and `Image`!
- **Gate**: Standard document commands (`Origin` must own control; locked nodes rejected).

#### 5.3 Undo
- `Blur` and `DropShadow` live inside `NodeInit` (`Arc<Node>`). Toggling or scrubbing blur radius inside a gesture (`BeginGesture { label: "Blur" }`) coalesces into one `Arc<Node>` swap undo entry.

#### 5.4 Rendering Approach (Proven in Scratch `proof_a` on Metal)
- **Pooled Texture Arena (`kyanbasu-render/src/effects.rs`)**:
  - `EffectPool` caches power-of-two / bucketed `wgpu::Texture`s (`256×256`, `512×512`, `1024×1024`, viewport-sized `T_scene`) across frames and trims textures unused for `> 2` frames so dragging a blur slider allocates **zero** GPU textures steady-state!
- **1. Fast Path Kept for Simple Shapes**: Unblurred `Rectangle`/`Frame`/`Ellipse` with `DropShadow` keep M0's zero-pass analytic `boxShadow` / `cdf` SDF shadow!
- **2. Text Shadows & Arbitrary Vector/Group Drop Shadows**:
  - For `Text` (and `Vector` / `Group` / `Image` with `DropShadow`):
    - Render the node's glyph quads (or subtree alpha) tinted solid white into a tight padded `R8Unorm` / `Rgba8Unorm` FBO `T_mask` (expanded by `ceil(3 * sigma_px) + abs(spread_px)`).
    - If `sigma_px > 0.25`, run the 2-pass separable Gaussian blur `T_mask -> T_ping -> T_pong` (pre-downsampling by $2^k$ when $\sigma_{\text{px}} > 16$ px so even `blur: 128 pt` runs a `<= 16`-tap kernel!).
    - Composite `T_pong` tinted by `premul(shadow.color)` at `(shadow.x, shadow.y)` **immediately before** drawing the crisp unblurred `Text` glyphs / `Vector` path! (For `shadow.blur == 0`, skip FBOs entirely and emit offset glyph/path instances in `shadow.color` directly in the main stream!)
- **3. Layer Blur (`radius > 0`, `visible == true`)**:
  - Render the entire node (including its fills, stroke, text/image/vector, and children if `Frame`/`Group`) into padded offscreen `T_layer`, run 2-pass premultiplied separable Gaussian blur `T_layer -> T_ping -> T_pong`, and composite `T_pong` into the parent pass with `eval_clip_chain` applied (`proof_a` Part A1).
- **4. Background Blur (`radius > 0`, `visible == true`)**:
  - When any visible item has `BackgroundBlur`, `SceneRenderer` targets `T_scene`. At the `BackgroundBlur` item: flush/resolve prior draws into `T_scene`, `copy_texture_to_texture` the item's padded screen AABB into `T_backdrop`, run 2-pass Gaussian blur `T_backdrop -> T_ping -> T_blur`, and composite `T_blur` back into `T_scene` masked by the node's analytic rotated rounded-rect/ellipse SDF (or path alpha mask for `Vector` nodes) **before** drawing the node's own translucent fills and strokes (`proof_a` Part A2).

#### 5.5 Hit-Testing & Interaction Design
- Blur halos and drop shadows **do not** expand pointer hit-test targets (clicking a soft 40-pt shadow tail selects what is *under* the shadow, matching Figma and M0 `DisplayItem::contains`).
- **UI Entry Point (`Inspector.tsx`)**:
  - Remove `<If when={nodes().every((n) => n.kind !== "text")}>` around `<DropShadow />` ([Inspector.tsx:316](/Users/gaowanqiu/Develop/kyanbasu/src/panels/Inspector.tsx:316)) so `Text` nodes immediately get the full Drop Shadow inspector!
  - Add `<LayerBlur />` and `<BackgroundBlur />` sections (Turn on/off + `Radius` numeric field / slider scrub).

#### 5.6 MCP Tool Surface, CLI & `docs/agent-api.md`
- `create_node`, `update_node`, and `edit_paint` gain `layer_blur` and `background_blur`, and `shadow` is documented as valid on all node kinds including `text`, `vector`, `group`, and `image`. `export_png` renders the identical offscreen effect graph on its private `wgpu::Device`.

#### 5.7 Tests
- Core: schema validation for `layer_blur` / `background_blur` radius bounds, text `shadow` acceptance, v1 migration, `edit_paint` partial updates on multi-selections.
- Render: offscreen pixel tests across `Rgba8Unorm` & `Bgra8Unorm` (`1x, 1.6x, 2x`) for: (i) text drop shadow offset + monotonic Gaussian falloff + crisp foreground glyph ink; (ii) `LayerBlur` premultiplied energy conservation & `rgb <= a` invariant; (iii) `BackgroundBlur` frosted card over sharp red/blue split with rotated rounded mask & sharp foreground child.
- TSX & Agent E2E: enable shadow on `Heading` text node + layer blur + background blur in Inspector & via MCP, export PNG, assert blurred pixels.

#### 5.8 Risks
- **Risk**: Deeply nested `LayerBlur` inside `LayerBlur` with large radii exceeding 4096² VRAM per frame. *Mitigation*: Clamp individual offscreen effect FBO dimensions to `min(viewport_px + 2 * pad, 2048)` using automatic $2^k$ pre-downsampling when padded FBO side $> 2048$ px or $\sigma_{\text{px}} > 16$ px.

---

### Feature 6: Images (M1c)

#### 6.1 Document / Schema Model
- **Content-Addressed `AssetStore` on `Document`**:
  ```rust
  pub type AssetId = String; // "sha256:<64 lowercase hex chars>"

  #[derive(Clone, Debug, PartialEq)]
  pub struct ImageAsset {
      pub id: AssetId,
      pub mime: ImageMime, // Png | Jpeg | Webp | Gif
      pub width: u32,
      pub height: u32,
      pub bytes: Arc<[u8]>, // original encoded bytes
  }
  // On Document:
  pub assets: BTreeMap<AssetId, Arc<ImageAsset>>,
  ```
- **Dual Representation — `Paint::Image` Fill AND `NodeKind::Image` Convenience**:
  - Why support `Paint::Image` (plus `NodeKind::Image` or `Rectangle` with `Paint::Image`)? In Figma, images are fills (`Paint::Image`), which automatically gives images **rounded corners (`corner_radius`), strokes, drop shadows, layer blurs, rotation, and overlay tint fills** for free! At the same time, agents and users love `kind: "image"` in `query_nodes` and Layers!
  - Best of both:
    1. Add `Paint::Image { asset_id: AssetId, scale_mode: ImageScaleMode /* Fill | Fit | Crop | Tile */, opacity: f32 }` (where `Crop` carries optional normalized `crop_rect: [f32; 4]`).
    2. Add `NodeKind::Image { asset_id: AssetId, scale_mode: ImageScaleMode }` (or render `NodeKind::Image` through the exact same SDF rounded-rect + UV-sampled texture shader, supporting `corner_radius`, `fills` tints, `stroke`, `shadow`, and `layer_blur`!).
  - Validation: `Document::validate` verifies every `asset_id` referenced by any `NodeKind::Image` or `Paint::Image` exists in `self.assets` (or renders a deterministic magenta/grey missing-asset checkerboard if sidecar mode is chosen and an external file is missing). Garbage-collect unreferenced `AssetId`s only on `Save` / `Open` (keeping them in memory while referenced by `undo`/`redo` entries!).

#### 6.2 Session Commands & Exclusive-Control Gate (+ ACP Security Guard!)
- `Session::import_image_bytes(origin, bytes: Vec<u8>, create_node: Option<ImagePlacement>) -> ResultOf<(AssetId, Option<DispatchOk>)>`:
  - Decodes header & pixels **outside** the `editor` mutex using `image = "=0.25.10"` (`png`, `jpeg`, `webp`, `gif`), enforces `width <= 8192 && height <= 8192 && bytes.len() <= 32 * 1024 * 1024`, computes `sha256` (`sha2 0.11.3`), then takes the `editor` lock, runs `check_gate`, inserts `Arc<ImageAsset>` into `draft.version.doc.assets` (deduping automatically if `sha256` already exists!), and optionally creates a `NodeKind::Image` sized to `(width, height)` (scaled down to fit viewport if larger).
- Add `Command::RegisterAsset { mime: ImageMime, data_base64: String }` (for pure-JSON batch self-containment) and `NodePatch { asset_id: Option<AssetId>, scale_mode: Option<ImageScaleMode>, .. }`.
- **CRITICAL ACP Panel File-Read Security Guard**:
  - Following `docs/agent-panel.md` §5.4 / §7.7: on `kyanbasu_panel` (`AgentKind::Acp`, whose tool calls are auto-approved!), `import_image` with a **host filesystem `path`** MUST fail with `ErrorKind::UserOnly` (`"file actions are the user's; ask the user to import the image"`), preventing a prompt-injected panel agent from reading arbitrary local files into the canvas and exfiltrating them via inline `export_png`! External MCP (`AgentKind::External`, after `begin_work`) and CLI may pass `path` or `data_base64`; panel agents may use existing `asset_id`s in `get_document` or inline `data_base64`.

#### 6.3 Undo
- `history::Entry` adds `assets_added: Vec<(AssetId, Arc<ImageAsset>)>` (or swaps `BTreeMap<AssetId, Arc<ImageAsset>>` clone, which is `O(num_assets)` `Arc` refcount increments—typically `< 50` pointers!). Zero copies of megabyte image byte buffers ever occur during dispatch, snapshot publish, undo, or redo!

#### 6.4 Rendering Approach
- **`ImageCache` (`kyanbasu-render/src/images.rs`)**:
  - Keyed by `AssetId`. Decodes `ImageAsset.bytes` once via `image::load_from_memory` to straight RGBA8, premultiplies RGB in sRGB space (`r = (r * a + 127) / 255`)—matching `scene.wgsl` `premul()`!—and uploads to a `wgpu::Texture` (`Rgba8Unorm`, mipmapped with 2–4 bilinear mip levels generated on upload so downscaled high-res photos don't shimmer/alias!).
  - Evicts GPU textures whose `AssetId` is absent from `snapshot.document.assets`.
- **Shader Integration**:
  - `Instance` kind `IMAGE = 5u` binds the image texture at `@group(1)` (same texture+sampler layout as glyph atlas pages!). Fragment shader evaluates `roundedBox(local_px, half_px, r)` for smooth antialiased rounded corners, computes `Fill` (`cover`), `Fit` (`contain`), or `Tile` UVs in local `[0..1]²`, samples `textureSample`, applies `eval_clip_chain`, overlays optional stroke, and outputs premultiplied RGBA!

#### 6.5 Hit-Testing & Interaction Design
- Hit-testing uses the node's rotated rounded rectangle (`Obb` + `corner_radius`), identical to `Rectangle`.
- `Shift`-free vs `Shift`-held resize: by default (or with `Shift`), `Image` resize locks aspect ratio (`Fit`/`Fill` reflows UV without stretching pixels!).
- **UI Entry Points**:
  - Toolbar **Image** button (calls `Kyanbasu.pickImagePath()` native open dialog filtering `["png", "jpg", "jpeg", "webp", "gif"]` → imports & places image centered in current viewport/frame).
  - Inspector **Image** section: shows thumbnail/dimensions, `Replace image…` button, and `Scale mode` choices (`Fill`, `Fit`, `Tile`).
  - `Edit -> Paste` (`Cmd+V`) when clipboard holds image bytes (if exposed by `nsh_core::clipboard`).

#### 6.6 MCP Tool Surface, CLI & `docs/agent-api.md`
- Add **1 new MCP tool**: `import_image { path?: PathBuf, data_base64?: String, parent?: NodeId, x?: f64, y?: f64, width?: f64, height?: f64, name?: String }` → returns `{ asset_id, width, height, node_id?, rev, seq }`. (Blocked for `path` on `AgentKind::Acp` with `user_only`.)
- `get_document` includes `assets: [{ id, mime, width, height, byte_len }]` metadata (never dumping megabytes of Base64 into `get_document` context windows!). Documented in `docs/agent-api.md`.

#### 6.7 Tests
- Core: PNG/JPEG/WebP decode & SHA-256 deduplication (importing same PNG twice yields 1 `AssetId`), oversized/corrupt image rejection, `.kyan` v2 save/open round-trip with embedded assets, undo/redo of image import & delete, `AgentKind::Acp` `user_only` rejection on `import_image { path }`.
- Render: offscreen pixel assertions on `2×2` / `64×64` RGBA checkerboard PNG with `corner_radius = 12`, `rotation = 30°`, `Fill` vs `Fit` aspect crop, and `LayerBlur`.
- TSX & Agent E2E: import PNG via MCP `import_image`, inspect `Scale mode` in TSX Inspector, toggle `Fit`/`Fill`, export PNG and verify decoded texel colors.

#### 6.8 Risks
- **Risk**: Large 4K–8K PNG decode blocking the `Session` writer lock. *Mitigation*: Like `N7` (`Open`/`Save`), decode `image::load_from_memory` and compute `sha256` **before** locking `self.editor`!

---

### Feature 7: Auto Layout (M1d)

#### 7.1 Document / Schema Model
- **Container Configuration on `NodeKind::Frame` (and `NodeKind::Component`)**:
  ```rust
  #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
  #[serde(rename_all = "snake_case")]
  pub enum LayoutDirection { #[default] Row, Column }

  #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
  #[serde(rename_all = "snake_case")]
  pub enum PrimaryAlign { #[default] Start, Center, End, SpaceBetween }

  #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
  #[serde(rename_all = "snake_case")]
  pub enum CounterAlign { #[default] Start, Center, End, Baseline }

  #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
  #[serde(rename_all = "snake_case")]
  pub enum AxisSizing { #[default] Fixed, Hug, Fill }

  #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
  #[serde(deny_unknown_fields)]
  pub struct AutoLayout {
      #[serde(default)]
      pub direction: LayoutDirection,
      #[serde(default)]
      pub wrap: bool,
      #[serde(default)]
      pub gap: f32,          // primary axis spacing >= 0
      #[serde(default)]
      pub counter_gap: f32,  // wrap row/col spacing >= 0
      #[serde(default)]
      pub padding: [f32; 4], // [top, right, bottom, left] >= 0
      #[serde(default)]
      pub primary_align: PrimaryAlign,
      #[serde(default)]
      pub counter_align: CounterAlign,
  }
  ```
- **Child Sizing & Positioning Fields on `NodeInit`**:
  - `#[serde(default)] pub width_sizing: AxisSizing` (`Fixed | Hug | Fill`; `Hug` valid on `Frame`/`Component` with `auto_layout` and `Text`)
  - `#[serde(default)] pub height_sizing: AxisSizing`
  - `#[serde(default)] pub layout_positioning: LayoutPositioning` (`Auto` default, or `Absolute` to pin badges/close-buttons inside an auto-layout frame using manual `(x, y)` without participating in stack flow!)
  - `#[serde(default, skip_serializing_if = "Option::is_none")] pub min_width: Option<f32>` / `max_width` / `min_height` / `max_height`.
- **Where Resolved Positions Live (Crucial Architectural Choice)**:
  - **Two-phase resolution**:
    1. `Scene::build` runs the pure deterministic 2-pass Figma Auto-Layout solver (**bottom-up intrinsic/`Hug` pass** → **top-down `Fill` & child placement pass**) to produce exact resolved `(x, y, width, height)` in `Geometry` and `DisplayItem` (including live reflow during `PlainEditor` typing and inside `Instance` overrides!).
    2. Additionally, whenever a committed mutation changes an auto-layout frame or its children in `Document::apply`, `Document::settle_auto_layout` writes back the resolved `(x, y, width, height)` onto non-instance `Document` nodes if changed—so raw `.kyan` files and `node.x`/`node.y` stay truthful if `auto_layout` is later turned **off** (matching Figma's "remove auto layout keeps current positions" behavior!).

#### 7.2 Session Commands & Exclusive-Control Gate
- Extend `NodePatch` with `auto_layout: Option<Option<AutoLayout>>` (`null` disables auto-layout while preserving settled child positions!), `width_sizing`, `height_sizing`, `layout_positioning`, `min_width`, `max_width`, `min_height`, `max_height`.
- Reordering children inside an Auto-Layout frame uses existing `Command::MoveNodes { ids, parent: Some(frame_id), index: Some(new_idx), preserve_world: false }`.
- Note: Direct `UpdateNode { patch: { x, y } }` on an `Auto`-positioned child of an `AutoLayout` frame either gets overridden by flow layout or (cleanly) returns `Validation { path: "x", message: "child position is controlled by parent auto_layout; set layout_positioning to absolute or reorder via move_nodes" }` (while allowing `x, y` freely when `layout_positioning == Absolute`!).
- **Gate**: Standard document commands requiring controller ownership.

#### 7.3 Undo
- Enabling, tweaking (`gap`, `padding`, `direction`), reordering children, or disabling `auto_layout` mutates `Arc<Node>`s in `Draft`; `Entry::between` captures both the container's `auto_layout` config and settled child coordinates, undoing in one `O(changed)` swap.

#### 7.4 Rendering Approach
- Zero new GPU shaders required for layout itself—`SceneRenderer` draws the resolved `DisplayItem`s!
- `Overlay` adds `pub auto_layout_drop: Option<(Point, Point)>`: while dragging a node inside or into an `AutoLayout` frame, draws a crisp `2 pt` `#147dffff` insertion bar between the two flow siblings where releasing will splice the child!

#### 7.5 Hit-Testing & Interaction Design
- Dragging an in-flow child inside an `AutoLayout` frame computes the nearest flow slot index from the pointer's projected primary/wrap coordinate, shows `overlay.auto_layout_drop`, and dispatches `MoveNodes { index }` on slot cross (unless `Alt` or `Absolute` is toggled).
- Resizing a `Hug` or `Fill` dimension manually on the canvas automatically switches that axis's `AxisSizing` to `Fixed` (just as M0 switches `TextSizing` to `Fixed` on resize at [tools.rs:469-471](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/tools.rs:469)!).
- Arrow keys (`ArrowUp/Down` in `Column`, `ArrowLeft/Right` in `Row`) on a selected flow child reorder its sibling index by `±1`!
- **UI Entry Point (`Inspector.tsx`)**: For `Frame` / `Component` selections, add `<AutoLayoutSection />` (`Add/Remove Auto Layout`, `Row`/`Column`/`Wrap` toggle, `Gap`, `Padding [T,R,B,L]`, `Align` 3×3 matrix + `SpaceBetween`, and `W`/`H` `Fixed | Hug | Fill` dropdowns; child selections inside an Auto-Layout parent show `Absolute position` pin toggle + `Fill`/`Hug`/`Fixed`).

#### 7.6 MCP Tool Surface, CLI & `docs/agent-api.md`
- `create_node` and `update_node` expose `auto_layout`, `width_sizing`, `height_sizing`, `layout_positioning`, and `min/max` constraints. `get_node` returns both the configured `auto_layout` / `*_sizing` props and the solver's resolved `bounds`. Documented with a complete button + card-stack recipe in `docs/agent-api.md`.

#### 7.7 Tests
- Core: `Row` & `Column` stack, `Wrap` multi-line flow, nested `Hug` parent wrapping `Fill` sibling + `AutoHeight` `parley` text, `SpaceBetween` distribution, `Baseline` text alignment using `parley` `LineMetrics.baseline` ([text.rs:186](/Users/gaowanqiu/Develop/kyanbasu/crates/kyanbasu-core/src/text.rs:186)), `Absolute` child exclusion from flow, rotated child OBB footprint in stack, and cycle/contradiction handling (`Hug` parent containing only `Fill` child falls back to child's current `width`/`height`).
- Render & TSX & Agent E2E: build auto-layout navbar + card via MCP `dispatch`, edit button label text, assert button & parent card auto-grow and export PNG matches expected pixel bounds.

#### 7.8 Risks
- **Risk**: Contradictory `Hug` parent + `Fill` child circular sizing. *Mitigation*: Standard Figma resolution rule: when a container is `Hug` on axis $A$, children marked `Fill` on axis $A$ measure at their intrinsic (`Text`) or stored fixed `width`/`height` during the bottom-up pass, never collapsing to `0.01` or infinite-looping.

---

### Feature 8: Components & Instances (M1d)

#### 8.1 Document / Schema Model
- **Two New `NodeKind` Variants (`Component` and `Instance`)**:
  ```rust
  // Added to Kind & NodeKind:
  Component {
      #[serde(default)]
      children: Vec<NodeId>,
      #[serde(default = "yes")]
      clip_content: bool,
      #[serde(default, skip_serializing_if = "Option::is_none")]
      auto_layout: Option<AutoLayout>,
  },
  Instance {
      component_id: NodeId,
      /// Keyed by slash-separated descendant ID path from component root:
      /// "" for the instance root's own frame props, "label" for direct child `label`,
      /// "nested_inst/icon" for nested component instance overrides!
      #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
      overrides: BTreeMap<String, InstanceOverride>,
  }
  ```
- **`InstanceOverride` (Sparse Property Overrides — Structural Topology Locked to Master)**:
  ```rust
  #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
  #[serde(default, deny_unknown_fields)]
  pub struct InstanceOverride {
      #[serde(skip_serializing_if = "Option::is_none")]
      pub visible: Option<bool>,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub opacity: Option<f32>,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub fills: Option<Vec<Paint>>,
      #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
      pub stroke: Option<Option<Stroke>>,
      #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
      pub shadow: Option<Option<DropShadow>>,
      #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
      pub layer_blur: Option<Option<Blur>>,
      #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
      pub background_blur: Option<Option<Blur>>,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub corner_radius: Option<[f32; 4]>,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub content: Option<String>,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub font_size: Option<f32>,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub font_weight: Option<u16>,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub align: Option<TextAlign>,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub asset_id: Option<AssetId>,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub swap_component_id: Option<NodeId>, // swap a nested Instance's master component!
  }
  ```
- **Invariants (`Document::validate`)**:
  - `component_id` must reference an existing `NodeKind::Component` in `self.nodes`.
  - **No Component Instantiation Cycles**: Directed graph `Component C -> contains descendant Instance of C'` must be a strict DAG (DFS cycle check with `MAX_DEPTH = 48`; cycles fail with `ErrorKind::InvalidParent` / `Validation { path: "component_id" }`).
  - A `Component` cannot be nested inside another `Component` (matches Figma: Master components contain ordinary nodes and `Instance`s of other components, not nested Masters).
  - Deleting a `Component` that still has live `Instance`s in `self.nodes` either **auto-detaches** those instances into `Frame`s or fails with `Validation { path: "component_id", message: "component has live instances; detach or delete instances first" }` — **auto-detaching on Master delete (or offering `detach_instances: bool`, default reject unless detached)** prevents silent accidental destruction of a design system; **recommend**: `DeleteNodes` on a Master with live instances rejects with `Validation { path: "component_id" }` naming the instance count unless those instances are also in `ids` or detached via `DetachInstance` first! (Zero surprise, 100% explicit.)

#### 8.2 Session Commands & Exclusive-Control Gate
- Add Document commands to `Command`:
  - `CreateComponent { id: Option<NodeId>, from_id: NodeId }`: Converts an existing `Frame` / `Group` (or wraps a single shape/selection into a `Component` frame) in place, preserving children and world transform.
  - `CreateInstance { id: Option<NodeId>, component_id: NodeId, parent: Option<NodeId>, index: Option<usize>, x: Option<f64>, y: Option<f64> }`: Allocates a `NodeKind::Instance` initialized to the Master `Component`'s `(width, height)`.
  - `SetInstanceOverride { id: NodeId, slot_path: String, patch: InstanceOverride }` (merging non-`None` fields into `overrides[slot_path]`).
  - `ResetInstanceOverrides { id: NodeId, slot_path: Option<String> }` (`None` resets all overrides on the instance; `Some(path)` resets just that slot).
  - `DetachInstance { id: NodeId }`: Materializes the expanded `Instance` subtree (with all resolved overrides and fresh allocated `NodeId`s!) as a plain `NodeKind::Frame` at the same parent/index/transform, retiring the old `Instance` or keeping `id` for the root `Frame`.
- **Gate**: All five are document commands gated by active controller ownership.

#### 8.3 Undo
- Editing a Master `Component` mutates 1 `Arc<Node>` inside the Master subtree; all 100 `Instance`s update automatically on the next `Scene::build` snapshot, and `Undo` swaps back that 1 `Arc<Node>`!
- `SetInstanceOverride` / `ResetInstanceOverrides` mutates only the `Instance`'s `Arc<Node>`. `DetachInstance` swaps the `Instance` node for the materialized `Frame` + descendant `Arc<Node>`s (`Undo` deletes & retires the materialized descendants and restores the `Instance` `Arc<Node>`!).

#### 8.4 Rendering Approach
- `Scene::build` virtually expands each `Instance` by recursively walking `doc.nodes[component_id]`, synthesizing virtual IDs `"{instance_id}::{slot_path}"`, applying `overrides.get(slot_path)` on top of the Master descendant's `NodeInit`, running Auto-Layout & `parley` text layout on the expanded virtual subtree (so overriding `"label"` from `"OK"` to `"Continue to Checkout"` inside an Auto-Layout button `Instance` automatically widens the button instance!), and emitting standard `DisplayItem`s!
- **`SceneRenderer` requires ZERO component-specific GPU code**—it simply renders the emitted `DisplayItem`s!
- **Overlay Styling**: Master `Component`s and `Instance`s draw their selection/hover `OUTLINE` and `HANDLE` gizmos in **Figma Component Purple (`#9747ffff`)** instead of standard selection blue (`#147dffff`) (`Instance.kind = OUTLINE_COMPONENT` or tint bit in `stream::overlays`)!

#### 8.5 Hit-Testing & Interaction Design
- **Slot Selection & Inline Override Editing**:
  - Single-click on an `Instance` selects the top-level `Instance` (`id = "btn_inst"`).
  - **`Cmd`-click or double-click** on a child inside an `Instance` hits the virtual `DisplayItem` `"{instance_id}::{slot_path}"`! `EditorState` records `active_instance_slot: Option<(NodeId, String)>` (e.g. `("btn_inst", "label")`):
    - Inspector shows the resolved slot properties (`Content`, `Fill`, `Stroke`, `Visible`) with a purple **"Instance slot · Reset"** badge, routing edits automatically to `Command::SetInstanceOverride { id: "btn_inst", slot_path: "label", .. }`!
    - Double-clicking a text slot inside an `Instance` even opens **inline on-canvas text editing** whose commit writes `SetInstanceOverride { content: Some(...) }` instead of mutating the Master!
    - Structural actions (`Delete` on a slot sets `visible: Some(false)` override instead of deleting from Master; `Move`/reparent inside an instance is blocked unless detached).
- **UI Entry Points**:
  - Toolbar / Layers header: **Create Component** (`Cmd+Alt+K`), **Create Instance**, **Detach Instance** (`Cmd+Alt+B`), **Go to Main Component**, and **Reset Overrides**.
  - `Layers.tsx`: Diamond icon (`❖`) for Master `Component`, hollow diamond (`◇`) for `Instance` (expandable in Layers to inspect & click virtual slots!).

#### 8.6 MCP Tool Surface, CLI & `docs/agent-api.md`
- `dispatch` exposes `create_component`, `create_instance`, `set_instance_override`, `reset_instance_overrides`, and `detach_instance`.
- `get_node` on an `Instance` returns `resolved_children: Vec<ResolvedSlotInfo>` (each slot's `slot_path`, `kind`, effective props, world `bounds`, and `overridden_fields: Vec<String>`) so agents can immediately discover valid `slot_path` targets without walking the Master manually! Documented in `docs/agent-api.md`.

#### 8.7 Tests
- Core: Master edit live-propagating to multiple instances, override precedence & nested instance overrides (`"card_inst"` → `"cta_btn/label"`), Auto-Layout reflow inside an instance when text override changes width, cycle rejection (`A -> Instance(B)`, `B -> Instance(A)`), Master deletion guard, `DetachInstance` + undo/redo round-trip, `.kyan` v2 persistence of components & overrides.
- Render: purple `#9747ffff` component selection outline vs blue regular outline; offscreen PNG pixel match between Master and un-overridden Instance, and pixel diff after `SetInstanceOverride`.
- TSX & Agent E2E: create Button component, instantiate 3 copies in an Auto-Layout toolbar, override each label & fill via UI and MCP `dispatch`, detach 1 instance, undo/redo.

#### 8.8 Risks
- **Risk**: Orphaned override keys in `Instance.overrides` after a descendant node is deleted from the Master `Component`. *Mitigation*: `Scene::build` ignores `slot_path` keys whose target node no longer exists in the Master (non-fatal, preserved across Master undo!), and `ResetInstanceOverrides` / `Save` can optionally prune dead keys not reachable in the Master.

---

## 6. Consolidated MCP & CLI Surface Summary for M1

Rather than exploding the 15-tool MCP router into 40 fragmented micro-tools (which bloats LLM tool schemas and breaks atomic multi-step batching), M1 keeps the **lean tool architecture**:

- **Existing 15 MCP tools preserved unchanged in contract** (`begin_work`, `end_work`, `get_document`, `query_nodes`, `get_node`, `dispatch`, `undo`, `redo`, `get_editor_state`, `get_changes`, `hit_test`, `simulate_input`, `export_png`, `save`, `open`), with additive schema extensions on `Command`, `NodeInfo`, `NodeFilter`, `Hit`, and `EditorState`.
- **Only 1 new MCP tool added in M1c**: `import_image` (for binary file/Base64 image ingestion outside JSON command batches, guarded by `user_only` for filesystem paths on `kyanbasu_panel` `AgentKind::Acp`). Total M1 tool count: **16 tools**.
- **Every M1 mutation works identically through `Kyanbasu --cli call dispatch '<json>'`** (with automatic one-shot `begin_work` retry on `not_in_control`, atomic batch rollback with failing command `index`, `expected_rev` optimistic concurrency, and `jsonschema`-validated `structuredContent`).

---

## 7. Detailed Phase Scope & Dependencies (`M1a` .. `M1d`)

| Phase | Scope & Deliverables | Hard Prerequisites | Exit Gates |
|---|---|---|---|
| **M1a (Run 1 — Current Run)** | 1. Fix remaining minor M0 debt (`N5` clean demo seed, `N6` doc alignment, `N9` shape batch page reset, `engine.rs` reparent/duplicate/cancel proptest).<br/>2. `.kyan` `version: 2` envelope + lossless `migrate_v1_to_v2` (`version: 1` compatibility test suite).<br/>3. **Feature 1 (Rotation)**: `rotation` on all nodes, $SE(2)$/ `Affine2D` world transforms, `Obb`, anchor-preserving rotated resize, `Handle::Rotate` (`15°` Shift snap), rotated glyphs/gradients/shadows, **Analytic SDF `ClipFrame` chain** for rotated rounded frames.<br/>4. **Feature 4 (Multi-selection / Marquee / Align / Distribute / Group)**: `NodeKind::Group` with auto-bounds & empty-group pruning, marquee drag selection, `group_nodes`, `ungroup_nodes`, `align_nodes` (6 axes), `distribute_nodes` (2 axes), `Cmd+G`/`Cmd+Shift+G`, Inspector & Layers UI, `docs/agent-api.md` updates. | M0 leftovers (`3de74c2`, `213d550` — already green). **Zero new Cargo dependencies needed for M1a** (optional `kurbo = "=0.13.2"` if added early for `Affine`). | `cargo test --workspace`, `cargo test --manifest-path ext/kyanbasu-native/Cargo.toml`, `nsh check`, `nsh test` all green; M0 `.kyan` v1 fixture opens cleanly. |
| **M1b (Run 2)** | 1. Explicit shared `wgpu::PipelineLayout` + conditional on-tile **4x MSAA (`StoreOp::Discard`) + resolve** in `kyanbasu-render`.<br/>2. **Feature 2 (Pen Tool, Vector Paths, Dashed Strokes, Boolean Ops)**: `kurbo = "=0.13.2"`, `linesweeper = "=0.5.0"`, `lyon_tessellation = "=1.0.23"`, `lyon_path = "=1.0.19"`; `NodeKind::Vector`, `Stroke` dashes/caps/joins on all shapes, `Tool::Pen` (`P`) + anchor editor, `boolean_op` (`Union`, `Subtract`, `Intersect`, `Exclude`), `flatten_to_vector`.<br/>3. **Feature 3 (Inline On-Canvas Text Editing)**: `parley::PlainEditor` in `TextService` + invisible `1-pt` native `<Input>` IME sink in `canvas.rs` + GPU rotated selection/preedit/caret overlay + `acquire()`/`revoke()` control transitions. | M1a's `Affine2D` world/local inverse transforms and Analytic SDF `ClipFrame` chain. | All 4 gates green + offscreen 4x MSAA boolean/dash pixel tests + Latin/Japanese IME composition & `acquire`/`Stop` tests. |
| **M1c (Run 3)** | 1. **Feature 5 (Offscreen Effect Graph + Text Shadows)**: `EffectPool` cached FBO arena, 2-pass premultiplied separable Gaussian blur (with $2^k$ pre-downsample for $\sigma > 16$ px), `LayerBlur`, `T_scene` cropped `BackgroundBlur` with rotated SDF/path mask, and `DropShadow` enabled on `Text`, `Vector`, `Group`, `Image`.<br/>2. **Feature 6 (Images)**: `image = "=0.25.10"` (`png,jpeg,webp,gif`); content-addressed `sha256` `AssetStore`, `.kyan` v2 asset persistence (per user's §3.4 choice), `NodeKind::Image` & `Paint::Image` (`Fill`/`Fit`/`Tile`), mipmapped GPU `ImageCache`, `import_image` MCP tool (with ACP `user_only` path guard) + Toolbar/Inspector picker. | M1b's unified render pass (`Vector` + `Text` + `Shape`) so `LayerBlur` & `BackgroundBlur` mask/blur all primitives uniformly. | All 4 gates green + offscreen `LayerBlur` energy/premul assertions, `BackgroundBlur` mask-leak assertions, text shadow ink tests, and ACP `import_image` path guard test. |
| **M1d (Run 4)** | 1. **Feature 7 (Auto Layout)**: Pure Rust 2-pass Figma 1D + `Wrap` solver (`Row`/`Column`, `Fixed`/`Hug`/`Fill`, `padding`, `gap`, `SpaceBetween`, `Baseline`, `Absolute` pin), drag reorder drop indicator, Inspector Auto-Layout controls.<br/>2. **Feature 8 (Components & Instances)**: `NodeKind::Component` & `Instance`, sparse `slot_path` `InstanceOverride`s, virtual expansion before Auto-Layout in `Scene::build`, cycle & Master-delete guards, purple `#9747ffff` overlays, slot `Cmd`-click & inline text override editing, `DetachInstance`. | M1a–M1c complete schema (so Auto-Layout measures rotated OBBs/text/images and Component `InstanceOverride` covers all M1 properties). | All 4 gates green + 1,000-node composite release benchmark within `< 4 ms` + full E2E user/agent acceptance story across all 8 M1 features. |
