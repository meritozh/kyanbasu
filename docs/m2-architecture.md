# Kyanbasu M2 Architecture Decision Record

Date: 2026-12-24. Baseline: `/Users/gaowanqiu/Develop/kyanbasu` `main` at `93e6c94` (clean `[V]`), `../acp-universe` at `06f8428` (`[V]`), M1a–M1d complete and live-verified (`docs/m1-architecture.md:14` `[V]`). Schema `CURRENT_VERSION = 5`, committed fixtures `m0-v1.kyan`..`m1c-v4.kyan`, lockfiles frozen at `7afe402` (root `421` packages, `ext/kyanbasu-native/Cargo.lock` `396` packages, single `wgpu 30.0.2`, `nsh 0.10.1`, `rustc 1.100.1` `[V]`).

This record synthesizes the three independent M2 council proposals and their executed probes into one binding architecture for M2 (M2a–M2d) and an implementation-grade specification for M2a.

**M2a status (2026-12-24):** M2a implementation and adversarial headless QA are complete on `main` (`93e6c94..19c70cd`, `../acp-universe` at `06f8428` 44/44) on default `nsh 0.10.1` (`b799cb0`) and `rustc 1.100.1`: `cargo test --workspace --locked` 199 `#[test]` cases + `kyanbasu-acp` `client` binary passed (`38/38` `kyanbasu-render` with 37 offscreen Metal pixel tests on Apple M4 Max, 18-tool MCP `agent_e2e`), native `cargo test --locked` 4/4, `nsh check` clean, and `nsh test` 40/40 TSX + 4 native passed. Release 10k `snapshot::components_10k` passes well inside budget (`normalize` median `55.083 µs` <= `0.5 ms`, `Scene::build` median `1.70025 ms` <= `2.0 ms`, `Session::dispatch` median `4.279125 ms`). Both `Cargo.lock` (`421` packages) and `ext/kyanbasu-native/Cargo.lock` (`396` packages) plus `nsh.json` remain byte-identical to `7afe402` (`+0/-0` crates, single `wgpu 30.0.2`), and all five committed fixtures (`m0-v1.kyan`..`m1d-v5.kyan`) migrate cleanly to `CURRENT_VERSION = 6`. Per §12, live macOS AppKit/Metal verification (`M2a-7`) is deferred to [reviews/m2-deferred-live-verify.md](reviews/m2-deferred-live-verify.md). See §14 below and [architecture.md §13](architecture.md#13-m2a-as-built-19c70cd) for M2a deviations and the exact M2b starting baseline.

**M2b status (2026-12-24):** M2b implementation and adversarial headless QA are complete on `main` (`a7e8750..5a9932d`, `../acp-universe` at `06f8428` 44/44) on default `nsh 0.10.1` (`b799cb0`) and `rustc 1.100.1`: `cargo test --workspace --locked` 229 `#[test]` cases + `kyanbasu-acp` `client` binary passed (`48/48` `kyanbasu-render` with 47 offscreen Metal pixel tests on Apple M4 Max and 0 skips, 19-tool MCP `agent_e2e`), native `cargo test --locked` 4/4, `nsh check` clean, and `nsh test` 45/45 TSX + 4 native passed. Release 10k `snapshot::components_10k` passes well inside budget after migrating `layout.rs` to already-locked `taffy = "=0.16.1"` (`normalize` median `47.916 µs` <= `0.5 ms`, `Scene::build` median `1.241542 ms` <= `2.0 ms`, `Session::dispatch` median `3.303917 ms`; `rebuild_10k` median `922.375 µs`). `lockdiff.py` confirms `+0/-0` packages in both `Cargo.lock` (`421 -> 421`) and `ext/kyanbasu-native/Cargo.lock` (`396 -> 396`) with `DEPS-CHANGED` limited to `kyanbasu-core 0.1.0 ['taffy']` (`c13594e`) and a single `wgpu 30.0.2`; `nsh.json` is unchanged; and all six committed fixtures (`m0-v1.kyan`..`m2a-v6.kyan`) migrate cleanly to `CURRENT_VERSION = 7`. Live macOS AppKit/Metal verification remains deferred to [reviews/m2-deferred-live-verify.md](reviews/m2-deferred-live-verify.md). See §15 below and [architecture.md §14](architecture.md#14-m2b-as-built-5a9932d) for M2b deviations and the exact M2c starting baseline.

**Sources** (copied into `docs/research/m2/` in `3f71699`):
- [explore-neon.md](research/m2/explore-neon.md) — Architect #1 (`neon`): Multi-Page, Variables/Modes, Component Sets/Variants, SVG/M2 crate lockdiff probes, R12 10k incremental normalize probe.
- [explore-astra.md](research/m2/explore-astra.md) — Architect #2 (`astra`): `nsh 0.10.1` clipboard/drop/context-menu typecheck + headless `nsh test` + private `NSPasteboard` probes, Parley 0.14 ranged spans + Swash 0.2.11 emoji probes, `roxmltree` + `unicode-segmentation` lockdiff probe, M1c/M1d debt audit.
- [explore-carbon.md](research/m2/explore-carbon.md) — Architect #3 (`carbon`): Apple M4 Max Metal probes (`det = -1` flip SDF/lyon/linesweeper/clip, analytic InnerShadow & W3C 16 Blend Modes, Parley/Swash dual-slot single-batch emoji/decorations), macOS `NSPasteboard` icon trap & `Edit` menu responder audit, GPU overlays, zero-crate SVG probe.

Scratch probes live under `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/{neon,astra,carbon}/`.

**Labels:**
- **`[V]`** — Verified: directly read in cited source `file:line`, executed in an isolated probe command, or read from verified probe logs.
- **`[U]`** — Unverified: design target, external Figma convention, or runtime behavior not yet executed in the integrated live app window.
- A decision is binding for implementers unless marked `[U]`, in which case the implementer checks it first and reports contradictions rather than working around them.

---

## 1. Goal, Non-Goals, Invariants

### 1.1 Goal
M2 delivers all **8 user-approved pillars** plus **M1 tech debt** across four phased runs (M2a–M2d):
1. **M1 Tech Debt & Polish (M2a):** R12 10k high-fan-out incremental dirty-source `Document::normalize` optimization (`<= 0.5 ms` median), async off-thread `import_image` / `load_image` decode in the desktop UI (`PreparedImage` ticketed pipeline eliminating the Stop+Save `.expect` race), and all M1c/M1d/M1-live non-blocking review edge fixes.
2. **Multi-Page (M2a):** Single `.kyan` file with multiple ordered pages (switch, add, rename, delete, reorder, duplicate, background color), cross-page component references and moves, and generalized U7 delete-page-containing-main protection.
3. **Desktop Editing Ergonomics (M2a):** System clipboard copy/cut/paste of Kyanbasu nodes (including embedded images and cross-document instance auto-detach), paste image & Finder drag-drop image placement, right-click canvas context menu (`Menu.popup`), focus-reactive `Edit` menu, and z-order commands.
4. **Smart Guides, Snapping, Rulers & Layout Grids (M2b):** Interactive drag alignment guides, equal-spacing distance hints, GPU canvas rulers (+ optional persistent page ruler guides), and Frame layout grids (Uniform / Columns / Rows).
5. **Multi-Effects & Advanced Visuals (M2b):** Canonical `effects: Vec<Effect>` stack (multiple drop shadows, analytic + rasterized inner shadows, layer blur, background blur), W3C 16 layer Blend Modes (+ container `PassThrough`), `flip_x`/`flip_y` (`O(2)` transforms), and classic Constraints with gesture-start baseline evaluation.
6. **Rich Text Spans & Color Emoji (M2c):** Multi-style spans inside a single `Text` node via Parley 0.14 (bold/italic/underline/strikethrough/font/size/color/spacing/line-height), grapheme-cluster safe editing, and premultiplied `Rgba8Unorm` Color Emoji rendering in a single-batch dual-slot atlas.
7. **SVG Export & Import + Export Presets (M2c):** High-fidelity SVG export (`export_svg`), per-node multi-scale/format Export Presets + batch export (`export_batch`), and editable SVG import (`import_svg`, Finder drop, clipboard `<svg>` paste).
8. **Design Tokens / Variables & Modes + Component Sets / Variants & Properties (M2d):** Typed variables (`Color`, `Number`, `String`, `Boolean` + aliases), Light/Dark mode switching (Page and Frame/Instance overrides), property bindings, Frame-backed Component Sets / Variants, and Component Properties (`Boolean`, `Text`, `InstanceSwap`).

**Four-way completeness requirement (carried from M1):** Every feature ships with:
- a UI entry point (gated on `canEdit()` for mutations);
- an agent entry point (MCP and CLI via `dispatch`, or an explicitly justified snapshot/I/O tool);
- atomic undo/redo (`Arc<Node>` / `Arc<Page>` / `Arc<VariableStore>` swaps);
- `docs/agent-api.md` coverage with CLI examples and error kinds;
- automated tests across all four gates (`cargo test --workspace --locked`, native `cargo test --locked`, `nsh check`, `nsh test`) plus offscreen Metal pixel tests and unlocked live macOS verification where applicable.

### 1.2 Non-Goals for M2
- **Skew / arbitrary non-uniform shear transforms on nodes:** Node transforms remain orthogonal `O(2) ⋉ ℝ²` (`rotation`, `flip_x`, `flip_y`) so SDF distances, radii, strokes, and blur sigmas stay exact. Skewed imported SVG shapes bake into `Path` geometry.
- **Multi-file team libraries / cloud sync / multiplayer CRDT:** All cross-page component references and variable collections live inside one self-contained `.kyan` file.
- **External RTF/HTML rich-text clipboard conversion:** Inline text editing uses native plain-text clipboard; copying whole `Text` nodes preserves full rich spans via the Kyanbasu fragment format.
- **Live (non-destructive) boolean containers:** Booleans remain destructive (`M1 §12 U4`), producing editable `Path` nodes.
- **Prototyping interactions / animations / interactive flows** and **COLRv1 custom vector gradient emoji painter** (unless explicitly chosen in §12 U7).
- **Virtual component expansion:** Materialized instances (`M1 §3 D17`) remain binding unless measured R12 indexed normalization fails the `<= 0.5 ms` budget.

### 1.3 Binding Invariants (Carried from M0/M1)
Every M2 node re-checks these invariants (`[V docs/m1-architecture.md:58-77]`):
1. **Single mutation funnel & `Arc` swap undo:** Every document and editor edit enters through `Session::dispatch` (`crates/kyanbasu-core/src/session.rs:485` `[V]`). Undo stays `O(changed)` `Arc` pointer swaps (`crates/kyanbasu-core/src/history.rs:10-24` `[V]`), never cloning unchanged subtrees or image byte buffers.
2. **Exclusive human/agent control:** Default-deny gate (`session.rs:692-709`, `command.rs:289-305` `[V]`) and TSX `!canEdit()` (`src/store/editor.ts:88` `[V]`). Panel agents (`AgentKind::Acp`) remain blocked (`user_only`) from all host filesystem reads/writes (`crates/kyanbasu-agent/src/tools.rs:161-170, 321, 395` `[V]`). Stop, disconnect, and control transfer invalidate all in-flight async tickets.
3. **Lock-free rendering:** Renderer consumes immutable `Arc<RenderSnapshot>` published via `ArcSwap` (`session.rs:55, 360` `[V]`), holding zero locks across `SceneRenderer::draw` (`crates/kyanbasu-render/src/scene.rs:290` `[V]`).
4. **Schema migration continuity:** Every committed fixture (`m0-v1.kyan`..`m1c-v4.kyan`, plus `m1d-v5.kyan` captured before M2a schema work, and one new fixture per M2 phase) opens cleanly via pure `serde_json::Value` migrations (`crates/kyanbasu-core/src/file.rs:62-75` `[V]`). Future versions fail with `Validation { path: "version" }`.
5. **Toolchain & lockfile discipline:** Never upgrade/downgrade `nsh` (`0.10.1`), `wgpu` (single `30.0.2`), Rust (`1.100.1`), `apple-ship`, or any locked crate. Any new direct crate must be exact-pinned (`=x.y.z`) and audited against BOTH root `Cargo.lock` and `ext/kyanbasu-native/Cargo.lock` with `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/opus/scripts/lockdiff.py` (`removed=0`, zero version moves, single `wgpu 30.0.2`).
6. **Coordinates & DPI:** Camera works in logical points; `pixel = point × frame.scale()`.

---

## 2. Where the Council Agrees

All three proposals agree on the following core decisions, grounded in direct code reading and executed probes:

1. **Multi-Page Graph Architecture:** Keep one shared flat `Document.nodes: HashMap<NodeId, Arc<Node>>` and replace `Document.roots: Vec<NodeId>` with ordered non-empty `pages: Vec<Arc<Page>>` (never `NodeKind::Page` and never per-page `NodeStore`s) `[U]`. `Scene::build` walks only the active page (`active_page.roots`), keeping inactive pages at `0 ms` render cost.
2. **Materialized Instances + Indexed Dirty-Source Normalization (R12):** Keep materialized component instances (`M1 D17`) rather than switching to virtual expansion. Reading `document.rs:174-244`, `layout.rs:103-335`, and `components.rs:456-624` `[V]` confirmed that `b0f80a5`'s `2.612–2.701 ms` 10k normalize (`docs/m1-architecture.md:882` `[V]`) stems from 9 full-document scans and unconditional `9,900`-node `originals` capture (`483.9–499.9 µs` alone in Neon's `r12_probe` `[V]`). An in-memory derived `DocIndex` (`source -> copies`, layout/group flags) plus write-site dirty tracking brings 99-copy leaf propagation to **`3.54–3.83 µs` median** (`> 680×` speedup `[V scratch/neon/r12_probe/bench.rs]`) while `HashMap<NodeId, Arc<Node>>` 10k clone takes only `101.5–106.6 µs` `[V]`.
3. **Async Image Pipeline & M1c/M1d Debt Closure First:** Convert `Kyanbasu::import_image` and `load_image` (`ext/kyanbasu-native/src/bridge.rs:469-485` `[V]`) to `pub async fn` off-thread decode using a `PreparedImage(hash, Arc<ImageData>)` handle that eliminates the `session.rs:451-453` `.expect("just inserted")` Stop+Save race (`m1c/review.md:42` `[V]`), and close all M1c/M1d/live review non-blocking items in M2a before new features.
4. **Desktop Clipboard, Drop & Context Menu Feasibility (`nsh 0.10.1`):**
   - `nsh.json` omits `"capabilities"` (`nsh.json:1-21` `[V]`), so `Access::all().allows_clipboard()` is ALREADY `true` (`nsh-core-0.10.1/src/access.rs:60-65, 2915, 3815-3816` `[V]`) — **no `nsh.json` edit required**.
   - `CanvasProps` accepts `onFileDragEnter`, `onFileDragLeave`, `onFileDrop`, and `onContextMenu`, and `Menu.popup(items, e.pagePosition)` + `Clipboard` (`writeText`/`readText`/`readFiles`/`readImage`) all typecheck (`nsh check` `[V scratch/astra/typecheck/result.log]`) and pass headless `nsh test` 2/2 (`[V scratch/astra/desktop/result.log]`).
   - `ClipboardItem` does NOT accept custom MIME types (`TS2353` `[V scratch/astra/typecheck/negative.log]`). Tagged JSON via `Clipboard.writeText` is the clean zero-Obj-C default.
   - **Two verified macOS traps `[V]`:** (a) Finder file copies carry both `public.file-url` and a `public.tiff` file icon (`nsh-platform-macos-0.10.1/src/system.rs:1701-1788` `[V]`), so paste MUST check `readText` (tagged fragment) -> `readFiles` -> `readImage`; (b) `{ role }` dims on `<Canvas>` while custom `{ label, shortcut }` hijacks focused `<Input>` controls (`chrome.rs:2131-2158` `[V]`), requiring a focus-reactive `Edit` menu.
5. **Orthogonal `O(2)` Flip Transforms (`det = ±1`):** Standardize `local(n) = T(cx, cy) · R(θ) · S(flip_x ? -1 : 1, flip_y ? -1 : 1) · T(-w/2, -h/2)`. Carbon's Metal Probe 1 `[V scratch/carbon/probes.log]` verified SDF `roundedBox`, gradients, `lyon` (`cull_mode: None` at `scene.rs:105` `[V]`), `linesweeper` booleans, and analytic `ClipGpu` all work under `det = -1`. All three caught that `Affine::rotation_deg()` (`geometry.rs:94` `[V]`) fails by `180°` on `det < 0`, and Carbon additionally caught `tools.rs:913` (`rotated_resize_patch`) and `canvas.rs:29` (static resize cursors) `[V]`.
6. **W3C 16 Blend Modes on Pooled `T_scene`:** Keep the M0–M1b 1×/4× direct fast path untouched when all visible nodes are `Normal`/`PassThrough`. Carbon's Metal Probe 2 `[V scratch/carbon/probes.log]` verified all 16 W3C modes across 64 `(ab, as)` alpha pairs with 0 premultiplied-alpha violations (`rgb <= a`) and exact `ab == 0 => src` identity.
7. **Rich Text Spans & Swash Color Emoji:**
   - Keep `content: String` plus canonical sorted non-overlapping `spans: Vec<TextSpan>` over Unicode scalar offsets (compatible with M1b `EditText` and `<InlineSink>`), driving `parley 0.14.0` `ranged_builder` (`text.rs:137-164` `[V]`).
   - Both Astra (`[V scratch/astra/probe.log]`) and Carbon (`[V scratch/carbon/probes.log]`) verified `parley 0.14.0` mixed spans/metrics/caret/selection AND proved `swash 0.2.11` decodes Apple Color Emoji (`sbix`) as `Content::Color` **straight (unpremultiplied) RGBA8** (`rgb > a` on 606/845/58 pixels in Astra `[V]`, 381 pixels in Carbon `[V]`), requiring `(c * a + 127) / 255` premultiplication on upload.
   - Carbon discovered y-up `parley_engine::FontMetrics` decoration offsets (`underline_offset = -1.82`, `strikethrough_offset = +6.00` at 24pt `[V]`), requiring `y = gr.baseline() - offset`.
8. **Reject `usvg` for SVG Import; Keep Editable Primitives:** Neon's offline lockdiff + compile probe proved `usvg = "=0.48.1"` (`default-features = false`, `+9` crates) silently drops `<text>` and flattens primitives to paths, while default features (`+16` crates) pull duplicate `harfrust 0.12.0` causing `DEPS-CHANGED parley_engine 0.14.0` `[V]`. All three agree on an editable `roxmltree = "=0.21.3"` (`+0`, already locked via `fontique 0.14.0` `[V]`) + `kurbo` importer with strict security bounds (no DTD/entities/external URLs/scripting).
9. **Phase Ordering:** **M2a (v6) → M2b (v7) → M2c (v8) → M2d (v9)** with one schema bump and one frozen pre-bump fixture per phase.

---

## 3. Resolved Disagreements

| # | Topic | `neon` | `astra` | `carbon` | Binding Decision & Rationale |
|---|---|---|---|---|---|
| **D1** | Viewer page switching during agent control | `SetActivePage` in `changes_view()` with separate `agent_page` for implicit writes | Controller-only (`editor_only`) for shared active page; read-only `list_pages`/`get_document(page)` | Controller-only (`agent_working` while agent controls) | **Single `EditorState.active_page`, controller-only (`editor_only() = true`, NOT in `changes_view()`).** Adversarial flaw in split `active_page`/`agent_page`: `hit_test`, `simulate_input`, and default `export_png` read the single live `Scene`; rendering a viewer page while the agent edits another page breaks agent queries unless two scenes are maintained. Confirmed via §12 **U1**. |
| **D2** | Page ownership field on `Node` | Derived `node -> page` in `DocIndex`; roots have `parent: None` | Derived `node -> page` in `DerivedIndex` ("no second writable membership") | Writable `Node.page: PageId` stored on every `Node` | **Derived `node -> page` in `DocIndex` (neon + astra).** A writable `Node.page` duplicates `Page.roots` and risks drift across reparent, cross-page move, paste, and undo. |
| **D3** | `nsh.json` clipboard config & paste ordering | Proposed `"access": { "clipboard": true }` + custom MIME fallback | Proved `nsh.json` needs no edit when unrestricted, `ClipboardItem` rejects custom MIME (`TS2353`), `KYAN/1` tagged JSON works | Verified no `nsh.json` edit; found macOS Finder `public.tiff` icon trap (`system.rs:1701`) & focus-reactive `Edit` menu (`chrome.rs:2131`) | **Zero `nsh.json` edits (`capabilities` omitted => granted `[V]`). Tagged JSON (`KYAN/1 <json>`, 8 MiB cap) via `Clipboard.writeText`/`readText`; paste priority `readText (KYAN/1) -> readText (<svg> M2c) -> readFiles -> readImage -> plain text`; focus-reactive `Edit` menu.** Confirmed via §12 **U2**. |
| **D4** | SVG Import crate (`roxmltree` vs `+ svgtypes`) | `roxmltree = "=0.21.3"` (`+0`) + `svgtypes = "=0.16.2"` (`+1` crate, 0 third-party `DEPS-CHANGED` `[V]`) | `roxmltree = "=0.21.3"` + `unicode-segmentation = "=1.14.0"` (both `+0`, already locked `[V]`) | `roxmltree = "=0.21.3"` (`+0`) + existing `kurbo` (`+0` total across M2 `[V]`) | **Adopt `roxmltree = "=0.21.3"` (`+0`) + `unicode-segmentation = "=1.14.0"` (`+0`) + `svgtypes = "=0.16.2"` (`+1`, zero `unsafe`, Linebender-maintained `[V]`).** Eliminates ~500 lines of error-prone custom CSS color/transform/length parsing for 1 isolated crate; zero-added-crate `roxmltree`-only stays an explicit choice in §12 **U6**. |
| **D5** | Inner Shadow rendering | Unified rasterized mask-invert + blur | Unified rasterized `A · blur(shift(dilate(1-A, spread), offset))` | **Hybrid:** 0-pass analytic SDF `INNER_SHADOW` (`_pad[0..2]`, `max_abs_diff = 0.809/255` `[V]`) + rasterized `1 - G_σ * erode(M, spread)` reusing `effects.wgsl` negative spread | **Carbon's Hybrid Analytic + Rasterized Inner Shadow.** Keeps 0 extra passes and `112 B` `Instance` for UI rectangles/cards/buttons with `< 1 LSB` verified accuracy `[V]`, while sharing 1 `orig_mask` across all raster shadows on `Path`/`Text`/`Image`. |
| **D6** | Color Emoji Atlas binding | Single-slot `@group(1)` switching R8 vs RGBA8 pages | Separate R8 & lazy RGBA8 atlases with shared byte budget, noting dual bindings | **Dual-slot `@group(1)`** (`@binding(0)` R8/image, `@binding(2)` lazy RGBA8 w/ `1×1` placeholder) — 1 draw call `[V]` | **Carbon's Dual-Slot `@group(1)` + Astra's `Content`-based branching & shared byte-budget eviction.** Mixed SDF + mono glyphs + color emoji + decorations render in 1 batch `[V]` with 0 extra GPU memory on non-emoji documents. |
| **D7** | Canvas Rulers rendering | GPU overlay pass (or TSX strips) | Fixed TSX strips outside `<Canvas>` | **100% GPU 1× overlay pass** (20pt strips, adaptive `1/2/5×10^k` ticks, `Inter` labels, excluded from `overlays: false` export) | **Carbon's 100% GPU 1× overlay pass** + 20pt hit-margin interception in `tools.rs` and `ZoomToFit` inset when `show_rulers == true`. Avoids 120Hz React re-layout and `<Canvas>` origin shift. |
| **D8** | Shadow offset under `flip_x`/`flip_y` & `rotation` | Node-local shadow offset (M1 U6) | Unified `local_transform` | Screen/world light-source direction in v7 | **Preserve M1 U6 node-local shadow offset by default** (maintains visual continuity on `m0-v1`..`m1d-v5` fixtures and 0-cost `scene.wgsl`), while offering world-space lighting as an explicit user choice in §12 **U4**. |
| **D9** | `effects` stack IDs & overrides (v7) | Canonical `effects: Vec<Effect>` (`<= 16`), replace legacy fields | Stable local `EffectId` per entry for bindings & selective overrides | Canonical `effects: Vec<Effect>` (`<= 16`, max 1 LayerBlur, 1 BackgroundBlur); rewrite overrides to `OverrideField::Effects` | **Canonical `effects: Vec<Effect>` (`<= 16`, max 1 `LayerBlur` & 1 `BackgroundBlur`) with stable `id: String` on every `Effect` (deterministic `"legacy_shadow"` / `"legacy_layer_blur"` / `"legacy_bg_blur"` in `v6_to_v7`), and atomic `OverrideField::Effects`.** Gives stable variable binding targets (`EffectColor(effect_id)`) without fragile index drift or complex per-effect override merging. |
| **D10** | Classic Constraints evaluation during drag | Incremental delta inside `Document::apply` per `UpdateNode` | Gesture-baseline evaluation during drag; settled previous state for scripted resize | Same (`draft.gesture_start` baseline) | **Gesture-baseline evaluation during interactive resize (`draft.gesture_start`), previous settled state on scripted/MCP `UpdateNode` (astra + carbon).** Prevents irreversible `0.01pt` clamp collapse when dragging small and back out. |
| **D11** | Rich Text grapheme boundaries | Unicode scalar offsets `[start, end)` | Scalar offsets for `EditText` + `unicode-segmentation = "=1.14.0"` (`+0`) extended grapheme stops for formatting & caret | Scalar offsets `[start, end)` | **Scalar offsets in canonical `spans` + `unicode-segmentation = "=1.14.0"` (`+0` crates `[V]`) grapheme-cluster enforcement for `format_text` / `style_text_range` and caret movement (astra).** Prevents splitting `👨‍👩‍👧‍👦` ZWJ sequences (`S/probe.log:6-31` `[V]`). |
| **D12** | Variables resolution & mode scope (M2d) | Normalize Pass 5 write-through; Page + Frame/Instance `mode_overrides`; 4 types; detach on delete | Separate authored vs effective scene; doc-wide active mode; reject string bind on rich spans; reject delete in use | Normalize Pass 0a write-through + Pass 4 re-eval; Frame/Instance `variable_modes`; 4 types | **Normalize write-through (`Pass 4a -> Pass 5 -> Settle`, preserving M1 D18 single truth) with Page + Frame/Instance `mode_overrides`, all 4 types + `Alias`, rejecting `String` bind on rich-span text (astra catch!), and auto-unbinding on direct `update_node`.** Delete-in-use & mode scope confirmed in §12 **U8**. |
| **D13** | Component Set override preservation on variant swap | Frame-backed Set; `PropId` first, then `(name, kind, path_index)` | Explicit `slot_id`s; reject unmapped (`unmapped: reject \| discard`); exposed prop single-writer rule | Frame-backed Set; `(name, kind)` match | **Frame-backed `ComponentSet` (0 new `NodeKind`) + Astra's single-writer rule for exposed props + 3-tier transfer (`PropId` -> explicit `slot_id` -> unambiguous `(name, kind)` fallback) with `on_unmapped: "drop" \| "reject"` (default `"drop"` + diagnostics).** Confirmed in §12 **U9**. |

---

## 4. Cross-Cutting Decisions

### 4.1 Schema Versioning & Migration Chain (`v5 -> v9`)
Consistent with M1 (`M1 §3 D8`, `file.rs:14-75` `[V]`):
- Every phase that changes the `.kyan` schema bumps `CURRENT_VERSION` by 1, captures a genuine fixture using the **untouched previous writer** before modifying any schema struct, and appends one pure `fn vN_to_vN1(&mut serde_json::Value) -> ResultOf<()>` transform before `#[serde(deny_unknown_fields)]` deserialization.
- Versions `0` or `> CURRENT_VERSION` fail with `Validation { path: "version" }`. Save always writes `CURRENT_VERSION`.

| Version | Phase | Fixture Frozen Before Bump | `vN -> vN+1` JSON Migration Step |
|---|---|---|---|
| **v5** | M1d (current) | `m0-v1`, `m1a-v2`, `m1b-v3`, `m1c-v4` `[V]` | *(baseline)* |
| **v6** | **M2a** | **`m1d-v5.kyan`** (auto layout, nested components + overrides, images, blurs, paths, groups, retired IDs) | Move `document.children` -> `document.pages = [{ id: fresh_page_id("p1"), name: "Page 1", children }]` (ensuring `id` collides with neither `nodes` nor `retired`, advancing `next_id` if needed); remove `document.children`; set `version = 6`. |
| **v7** | **M2b** | **`m2a-v6.kyan`** (multi-page, cross-page instance, page background) | On every node recursively: migrate non-null `background_blur`, `shadow`, `layer_blur` into `effects: Vec<Effect>` with deterministic IDs (`"legacy_bg_blur"`, `"legacy_shadow"`, `"legacy_layer_blur"`), remove the 3 legacy keys; rewrite `Instance.overrides` entries `"shadow" \| "layer_blur" \| "background_blur"` -> `"effects"`; default `blend_mode` (`"pass_through"` on `Frame`/`Group`/`Instance`, `"normal"` on leaves), `flip_x: false`, `flip_y: false`, `constraints: default`, `layout_grids: []`, `page.guides: []`; set `version = 7`. |
| **v8** | **M2c** | **`m2b-v7.kyan`** (multi-effects, inner shadow, blend modes, flips, constraints, layout grids, ruler guides) | Additive defaults (`Text.spans = []`, `Text.italic/underline/strikethrough = false`, `Node.export_presets = []`); set `version = 8`. |
| **v9** | **M2d** | **`m2c-v8.kyan`** (rich text spans, color emoji, imported SVG shapes, export presets) | Additive defaults (`document.variables = empty`, `page.mode_overrides = {}`, `node.mode_overrides = {}`, `node.bindings = {}`, `node.prop_bindings = {}`, `node.slot_id = None`, `Frame.component_set = None`, `Instance.prop_values = {}`); set `version = 9`. |

### 4.2 Multi-Page Document Model & Cross-Page Invariants
- **Single flat node graph:** `Document.nodes: HashMap<NodeId, Arc<Node>>` holds every node across all pages. `Document.pages: Vec<Arc<Page>>` (non-empty invariant: `pages.len() >= 1`).
- **Disjoint partition invariant (`Document::validate`):** Every `Page.id` is unique (`valid_id`), disjoint from `nodes` and `retired`. Every `root` in `page.roots` exists in `nodes`, has `parent == None`, appears in exactly one page's `roots`, and the union of all page root subtrees covers **100%** of `Document.nodes` with zero cycles and depth `<= MAX_DEPTH (64)`.
- **Derived page index:** `DocIndex.node_to_page: HashMap<NodeId, PageId>` provides O(1) page lookup for `get_node`, `move_nodes`, `Go to Main`, and `Entry.hint_page`. No writable `Node.page` field exists (D2).
- **Cross-page components:** `Instance.component: NodeId` and `Node.source: Option<NodeId>` resolve globally through `Document.nodes`. `Document::guard_delete` (`components.rs:79-106` `[V]`) generalizes unchanged to `DeletePage { id }`: deleting a page collects its entire root closure and rejects with `Validation { path: "component" }` (listing the blocking instance ID and page) if any main component on that page has a live instance on another page. Deleting a page when all instances live on the same page succeeds and retires all deleted node IDs plus the deleted `PageId`.
- **Per-page editor state & global undo:** `EditorState` holds `active_page: PageId` and session-only `page_views: BTreeMap<PageId, PageView { camera, selection, expanded }>` (not persisted in `.kyan`). Undo/Redo is document-wide (`history::Entry` stores `pages: Option<[Vec<Arc<Page>>; 2]>` and `hint_page: Option<PageId>`). Restoring an entry automatically switches `active_page` to `hint_page` if it still exists and differs from the current page.
- **Scene caching (`session.rs:394-400` `[V]`):** `Scene` cache key changes from `Arc::as_ptr(&doc)` alone to `(Arc::as_ptr(&doc), active_page.clone(), mode_epoch)`. Inactive-page geometry queries (`get_node` on an inactive page, or `export_png`/`export_svg` targeting a non-active page) build an immutable projection of that target page on demand without mutating `EditorState.active_page`.

### 4.3 Unified `Document::normalize` Pass Ordering (M2a–M2d)
`Document::normalize_checked(&mut self, dirty: &DirtySet, measure: &mut dyn Measure) -> ResultOf<bool>` executes inside the single locked `Session::dispatch` transaction (at batch end when no gesture is open, at `CommitGesture`, and once on `Document::open` without marking dirty):

```text
Document::normalize_checked(dirty, measure):
  0. Fast-Path Eligibility (M2a R12):
     If doc_index is valid
        && !dirty.structural
        && !dirty.variables_or_modes
        && !dirty.variants_or_props
        && dirty.nodes are all non-container leaf sources (no layout/group/path/text-autosize/constraints impact):
       -> For each id in dirty.nodes:
            For each copy_id in doc_index.source_to_copies[id]:
              sync_single_leaf(id -> copy_id) respecting outer-owner overrides
       -> Update touched_trees; if any touched tree has layout_frames/groups/paths/auto-text,
          run scoped settle on those roots only.
       -> Return (observed 3.54–3.83 µs median @ 10k 99-copy fan-out [V]).

  1. Pass 4a — Component, Variant & Property Sync (M1d + M2d):
     - Build topological `instance_order` scoped to mains affected by `dirty` (full graph on structural/open/undo),
       including `InstanceSwap` targets; reject cycles and nesting depth > 48 (`MAX_COMPONENT_DEPTH`).
     - For each affected instance in topological order:
       * If enclosing main depends on an unsettled nested instance, flush Steps 2 + 3 for that subtree first
         (generalizing M1d's `unsettled` flush at `components.rs:470-477` [V]).
       * Sync tree structure, apply Component Properties (`Boolean`, `Text`, `InstanceSwap`), propagate `bindings`
         and `mode_overrides`, and overlay local `overrides` (skipping fields owned by exposed properties).

  2. Pass 5 — Variable & Mode Resolution Write-Through (M2d; O(1) no-op when `variables.is_empty()`):
     - Walk affected pages/roots top-down maintaining `ModeStack` (`collection.default_mode` -> `Page.mode_overrides`
       -> ancestor `Frame`/`Instance.mode_overrides`).
     - For every node with non-empty `bindings` (indexed via `DocIndex.bound_nodes`), resolve each variable
       (following `Alias` chains up to `MAX_ALIAS_DEPTH = 16`), validate target constraints, and write into
       `node.props` ONLY when the resolved value actually differs (never mutating `overrides`).

  3. Settle — Geometry & Layout (M1a–M1d + M2b/M2c):
     - Pass 3 (`path::refit`): dirty `Path` leaves only (full scan on open).
     - Pass 0 (`layout::measure_leaves`): dirty `Text` (including M2c rich `spans`) and bounded leaves only.
     - Loop `0..=MAX_DEPTH`:
         Pass 1 (`layout::run` on dirty-touched Auto Layout roots)
       + Pass 2 (`fit_groups` on dirty-touched Groups; retire empty groups).
       (Note: M2b Classic Constraints run synchronously inside `Document::apply` on `Frame` or `Instance` resize from
        `gesture_start` baseline / settled state, BEFORE `normalize`, never fighting Auto Layout.)

  4. Guarded `Arc::ptr_eq` Restoration (M2a R12):
     - Capture pre-settle `originals` ONLY for touched root trees where `DocIndex` indicates at least one
       Auto Layout frame or `Group` exists (`components.rs:601` fix: eliminates `484–500 µs` waste [V]).
     - Restore original `Arc<Node>` pointers where final `(parent, props)` equal pre-sync state.
```

**Proof of Invariants:**
- **Idempotence (`Arc::ptr_eq`):** Pass 4a + Pass 5 + Settle is strictly acyclic (topological `instance_order` + `MAX_ALIAS_DEPTH = 16` + `0..=MAX_DEPTH` settle) and checks value equality before `Document::edit()` plus guarded pre-sync `Arc` restoration. Running `normalize_checked` a second time mutates zero nodes, leaving every `Arc<Node>` pointer-equal (`Arc::ptr_eq`).
- **Cycle safety:** Component/InstanceSwap cycles fail at `instance_order` before any mutation commits; Variable alias cycles fail on variable write (`Validation { path: "variable" }`) and are bounded at `MAX_ALIAS_DEPTH = 16`.
- **Single truth (`M1 D18`):** Resolved variable values, component props, rich text boxes, and layout coordinates live on real `Node`s; undo captures exact final `Arc` swaps automatically.

### 4.4 Render Pass Structure & Layer Graph Evolution (M2a–M2d)
- **M2a:** Unchanged M1c render graph (`SceneRenderer::draw` at `scene.rs:290` `[V]`), plus M1c debt fix clamping `Op::Push`/`Op::Shadow` allocation `Area` to visible parent bounds + filter support and clamping `Op::Backdrop` scissor (`effects.rs:235-252, 338-343` `[V]`).
- **M2b (`flip_x`/`flip_y`, Multi-Effects, W3C 16 Blend Modes, Overlays):**
  - **Negative determinant (`det = -1`):** Zero pipeline changes (`cull_mode: None` `[V scene.rs:105]`, analytic `ClipGpu` and `lyon` verified on Metal `[V]` Probe 1). Extend `OUTLINE` pixel snap in `scene.wgsl:71` to axis-aligned flips.
  - **Analytic Inner Shadow (`KIND_INNER_SHADOW = 8u`):** Packs local `[s.x, s.y]` into existing `Instance._pad[0..2]` (`sizeof(Instance)` stays `112 B`). Runs inside the 1× direct pass (`0` extra passes, `< 1 LSB` error `[V]` Probe 2) for opaque SDF nodes without image fills. Nodes with inner shadows and opacity below 1 composite in an isolated layer so opacity applies once.
  - **Rasterized Multi-Shadow & Inner Shadow (`Op::Shadow` / `Op::InnerShadow`):** Shares **1 live `orig_mask` surface** per node across all `K` drop shadows and `M` inner shadows on `Path`/`Text`/`Image`, and uses `1 - G_σ * erode(M, spread)` reusing existing negative-spread erosion in `effects.wgsl:62-71` `[V]`.
    - Drop shadows include stroke and miter extents. When fills and strokes coexist with both shadow kinds, replace the full mask with fill coverage after the drop shadows. Stroke-only paths use stroke coverage for both and draw the inset last.
  - **W3C 16 Blend Modes:** `Op::Push` gains `blend_mode: BlendMode`. When all visible nodes are `Normal`/`PassThrough` and require no layers, raster masks or backdrops, `stream.ops` stays empty and the **1×/4× direct fast path is 100% preserved**. Non-`Normal` `Op::Pop` copies the tight `blurred ∩ parent` AABB tile via DMA `copy_texture_to_texture` into a pooled `backdrop` texture and composites via scissored `filters.replace` (`blend: None`) executing verified premultiplied W3C math (`0` `rgb > a` violations across `1,024` tests `[V]` Probe 2).
  - **Overlays (1× `ui` pass, skipped when `opts.overlays == false`):** Back-to-front: (1) Frame Layout Grids (world-space translucent `SHAPE` bands carrying the owning Frame's `ClipGpu`, density-culled when `size * zoom < 4px`); (2) Smart Guides, snap markers & `#ff3366ff` distance pills (`SHAPE` + bundled `Inter` `GLYPH`); (3) existing selection/hover/marquee/handles; (4) Canvas Rulers (`20pt` top/left screen-space strips + `1/2/5×10^k` ticks + `Inter` coordinates).
- **M2c (Rich Text Decorations & Dual-Slot Color Emoji Atlas):**
  - `@group(1)` extends to 3 bindings: `@binding(0)` `atlas` (`R8Unorm` / `Paint::Image`), `@binding(1)` `atlasSampler`, `@binding(2)` `colorAtlas` (`Rgba8Unorm`, lazy `1024²` pages with permanent `1×1` transparent fallback — `0` extra GPU memory without emoji).
  - `Batch` tracks `(mono_page: Option<usize>, color_page: Option<usize>)`, merging consecutive shapes, mono glyphs, `COLOR_GLYPH`, and underline/strikethrough bars into **1 draw call** (`[V]` Probe 3).
  - `swash 0.2.11` `Content::Color` bitmaps premultiply straight RGBA8 on upload (`(c * a + 127) / 255`), use `bin = 0`, and emit `texel.a * clipCoverage` in mask mode so emojis cast accurate drop/inner shadows.
- **M2d:** Zero renderer shader/pipeline changes! Variables & Variants write through in `normalize`; optional dashed purple overlay border for `ComponentSet` frames uses existing `OUTLINE` / `STEM` overlay instances.

### 4.5 Exclusive Control Gate Rules & MCP / CLI Surface
- **Default-deny gate (`session.rs:692-709`, `command.rs:289-305` `[V]`):** Every new mutating `Command` is automatically controller-only and rejected with `agent_working` / `not_in_control` / `stopped_by_user`.
- **Explicit `editor_only()` / `changes_view()` additions across all of M2:**
  - `SetActivePage { id }` (M2a): **`editor_only() = true`, NOT in `changes_view()`** (controller-only per D1/U1; no undo).
  - `SetViewOptions { snapping?, smart_guides?, snap_grids?, show_rulers?, show_layout_grids? }` (M2b): **`changes_view() = true`** (purely visual viewport toggles like `SetCamera`/`SetLayerExpanded`; no undo; viewers may toggle rulers/grids without mutating the document!).
- **MCP / CLI Surface:**
  - All document edits use `dispatch` (`Command` tagged `snake_case` via `schemars`, automatic CLI access via `Kyanbasu --cli call dispatch '<json>'`).
  - **New dedicated MCP tools beyond `dispatch` (strictly limited to read-only snapshots and out-of-lock I/O):**
    1. `list_pages` (M2a, read-only): returns `{ active_page, pages: [{ id, name, background, root_count, node_count }] }`.
    2. `copy_nodes { ids }` (M2a, read-only): returns a `KYAN/1` clipboard fragment JSON (with bounded inline images) without mutating OS clipboard or document. (Agents never touch the user's OS clipboard!)
    3. `query_snap { page?, ids, delta, handle?, zoom? }` (M2b, read-only): returns proposed snapped delta + guide lines + spacing hints without mutating document.
    4. `import_svg { data?, path?, name?, parent?, page?, x?, y?, policy? }` (M2c, controller-only, `spawn_blocking` parse outside lock): mirrors `import_image`; **`AgentKind::Acp` passing `path` returns `user_only`**.
    5. `export_svg { page?, region?, outline_text?, path? }` (M2c, read-only snapshot; `path` requires controller or user, **`AgentKind::Acp` passing `path` returns `user_only`**): returns `{ svg, width, height, rev, warnings }`.
    6. `export_batch { jobs: [{ page?, id, preset_ids? }], directory }` (M2c, external controller-only; **`AgentKind::Acp` always returns `user_only`**): pins one revision and writes atomic temp+rename files with collision preflight and path-traversal guards.
    7. `get_variables`, `get_component_set { id }`, `get_text_runs { id }` (M2c/M2d, read-only queries).
  - Existing tools extended backward-compatibly: `get_document` gains `active_page`, `pages`, optional `page?`; `query_nodes` gains optional `page?` (default active page; `"*"` for all pages); `get_node` adds `page_id`; `get_editor_state` adds `active_page` and M2b view options; `export_png` gains optional `page?`.

### 4.6 Dependencies, Pins & `lockdiff.py` Audit Table
All probes ran offline against exact copies of root `Cargo.lock` (`421` pkgs) and `ext/kyanbasu-native/Cargo.lock` (`396` pkgs) using `lockdiff.py` (`[V]`):

| Phase | Direct Pin Added (`kyanbasu-core`) | Root `Cargo.lock` | Native `Cargo.lock` | Third-Party `DEPS-CHANGED` | `wgpu` | Probe Evidence |
|---|---|---|---|---|---|---|
| **M2a** | *(none)* | `421 -> 421` (`+0/-0`) | `396 -> 396` (`+0/-0`) | None | `['30.0.2']` | Byte-identical to `7afe402` `[V]` |
| **M2b** | `taffy = "=0.16.1"` (already locked, U10) | `421 -> 421` (`+0/-0`) | `396 -> 396` (`+0/-0`) | None | `['30.0.2']` | Only core adds `taffy`, then both locks freeze `[V]` |
| **M2c** | `roxmltree = "=0.21.3"` (already locked), `unicode-segmentation = "=1.14.0"` (already locked), **`svgtypes = "=0.16.2"`** (subject to §12 U6) | `421 -> 422` (`+1/-0`) *(or `+0/-0` if U6 chooses `roxmltree`-only)* | `396 -> 397` (`+1/-0`) *(or `+0/-0`)* | **None** (`kyanbasu-core 0.1.0` only) | `['30.0.2']` | `[V]` Neon `roxmltree_svgtypes`, Astra `candidate/result.log`, Carbon `lockdiff.log` |
| **M2d** | *(none)* | `422 -> 422` (`+0/-0`) | `397 -> 397` (`+0/-0`) | None | `['30.0.2']` | Frozen after M2c `[V]` |

**Lockfile audit rule (every phase):** Save both lockfiles pre-change; run `lockdiff.py` on root and native (`removed=0`, zero version moves, zero third-party `DEPS-CHANGED`, single `wgpu 30.0.2`); re-verify `nsh check && nsh test` host graph resolution.

---

## 5. Implementation-Grade Specification for M2a

M2a closes all M1 tech debt + R12, introduces Multi-Page (Schema v6), and delivers Desktop Editing Ergonomics (Clipboard, Image Paste/Drop, Right-Click Context Menu, Z-Order) with **zero new crates** (`added=0, removed=0`).

### 5.1 M1c / M1d / M1-Live Tech Debt & Async Images (`M2a-0`, `M2a-2`)
1. **Capture `m1d-v5.kyan` first (`M2a-0`):** Generate and commit `crates/kyanbasu-core/tests/fixtures/m1d-v5.kyan` using the untouched v5 writer before any schema change, containing: Auto Layout frames (`Hug`/`Fill`/`Wrap`/absolute child), materialized component + nested instance + field overrides, embedded PNG/JPEG `Paint::Image`, `layer_blur`/`background_blur`/text `shadow`, `Path` (`evenodd` + dashed stroke), rotated `Group`, and non-empty `retired`.
2. **All M1c review non-blocking fixes (`m1c/review.md:41-54` `[V]`):**
   - `crates/kyanbasu-core/tests/images.rs:221-232`: explicitly test `StrokeAlign::Inside` miter expansion alongside `Center`.
   - `crates/kyanbasu-core/src/image.rs:129-138`: classify `zune-jpeg` dimension-exceeded errors (`> 8192`) as `Validation { path: "image.dimensions" }` (matching PNG) without raising decode limits.
   - `crates/kyanbasu-core/src/paint_edit.rs:50` & `model.rs:669`: precise error message for `Paint::Image` on `StrokeColor`/`FillMode`; validate `(v as f32).is_finite()` on image transform entries.
   - `crates/kyanbasu-render/src/scene/effects.rs:235-252, 338-343`: intersect `Op::Push`/`Op::Shadow` allocation `Area` with visible parent bounds + filter support (preventing zoomed-in downsampling), defensively clamp `Op::Backdrop` scissor rect to `dst.size`, and skip empty rects; add cropped-vs-full Metal pixel regression test at 1×/2×.
3. **All M1d review non-blocking fixes (`m1d/review.md:57-64` `[V]`):**
   - `crates/kyanbasu-core/src/document.rs:461-470`: in `BooleanNodes`, reset `SizingMode::Hug` axes to `SizingMode::Fixed` on the resulting `NodeKind::Path`.
   - `crates/kyanbasu-core/src/components.rs:40-41`: unify `(Frame, Instance)` accessor for `layout` and `clip_content` so detaching a nested instance inside an outer main preserves `Layout`/`ClipContent` overrides on outer instances.
   - `crates/kyanbasu-core/src/text.rs:122`: share `text_axes` predicate with `snapshot.rs:271-282` so `Hug` text does not prematurely wrap mid-gesture.
   - `crates/kyanbasu-core/src/document.rs:538-648`, `components.rs:159-165`: skip recording phantom `OverrideField::X`/`Y` when `AlignNodes`/`DistributeNodes`/`RotateNodes` touch `LayoutPositioning::Auto` children inside a flow layout container.
   - `crates/kyanbasu-core/src/tools.rs:620-628`: when handle-resizing a `Group` with `SizingMode::Fill` on an axis, switch that axis to `SizingMode::Fixed` before scaling descendants.
   - `src/panels/Inspector.tsx:106, 517` & `src/store/editor.ts:249`: enable `Radius` and `FrameLayout` controls for `kind === "frame" || kind === "instance"`; allow `eligibleComponent()` to promote a standalone instance root (`kind === "instance" && !n.source`) into a new main component.
   - `src/store/menu.ts:76-82` & `crates/kyanbasu-core/tests/input.rs`: ensure `Select All` cancels pending `rAF` selection flush cleanly and add `points` `PointerCancel` regression test.
4. **Async `import_image` / `load_image` & `PreparedImage` (`M2a-2`):**
   - Add `pub struct PreparedImage { pub hash: String, pub data: Arc<ImageData> }` returned by `ImageStore::prepare(bytes) -> ResultOf<PreparedImage>` (decodes strictly outside BOTH `Session.editor` and `ImageStore` locks, never mutating `ImageStore` prematurely).
   - Commit via `Session::commit_prepared_image(ticket, prepared, target)` under the `Session.editor` lock: validates exclusive control + `expected_generation` + `expected_page` + `control_epoch` (rejecting stale completions after Stop, control transfer, New/Open, or page switch with zero blob leaks!), inserts `prepared.data` into `ImageStore` atomically on commit, and eliminates `session.rs:451-453` `.expect("just inserted")` completely.
   - Convert `Kyanbasu::import_image` and `Kyanbasu::load_image` (`ext/kyanbasu-native/src/bridge.rs:469-485` `[V]`) to `pub async fn` offloading file read + `ImageStore::prepare` to a blocking worker thread (`tokio::task::spawn_blocking` / dedicated thread + oneshot), shared identically by `Insert -> Image…`, Inspector image replace, clipboard image paste, and Finder drag-drop!

### 5.2 R12 Incremental Dirty-Source `Document::normalize` (`M2a-1`)
- **Derived `DocIndex` (in-memory only, `#[serde(skip)]`, behind `OnceLock<Arc<DocIndex>>` on `Document` or maintained on `Draft`):**
  - `source_to_copies: HashMap<NodeId, Vec<NodeId>>` (every materialized node mapped from its `source` ID)
  - `component_to_instances: HashMap<NodeId, Vec<NodeId>>`
  - `node_to_page: HashMap<NodeId, PageId>` (added in `M2a-3`)
  - `root_flags: HashMap<NodeId, RootFlags { has_layout: bool, has_group: bool, has_path: bool, has_auto_text: bool }>` (per root subtree)
- **Write-site dirty tracking (`DirtySet`):**
  - `Document::edit(id, rev)` records `id` into `dirty.nodes: BTreeSet<NodeId>`.
  - Structural mutations (`CreateNode`, `DeleteNodes`, `MoveNodes`, `GroupNodes`, `UngroupNodes`, `CreateComponent`, `CreateInstance`, `DetachInstance`, `ResetOverrides`, `BooleanNodes`, `FlattenNodes`, `PasteNodes`, `Open`, `Undo`/`Redo`) set `dirty.structural = true` and invalidate `DocIndex`.
- **Fast path & guarded capture:**
  - On non-structural edits where every `id` in `dirty.nodes` is a non-container leaf without `has_path`/`has_auto_text` resize side-effects, propagate directly to `source_to_copies[id]` in dependency order, respecting outer-owner overrides (`[V]` `3.54–3.83 µs` median on 99 copies).
  - In `components.rs:601`, capture pre-settle `originals` ONLY for touched root trees where `root_flags.has_layout || root_flags.has_group`.
  - Scope `path::refit` and `layout::measure_leaves` to `dirty.nodes` (full scan only on `Document::open`).
- **Verification:** Differential test running identical random command streams against both indexed `normalize_checked` and the unindexed full-scan reference oracle (asserting identical JSON serialization, `changed_ids`, `Arc::ptr_eq` stability, and undo/redo). Release benchmark `cargo test --locked --release -p kyanbasu-core components_10k -- --ignored --nocapture --test-threads=1` MUST record `normalize <= 0.5 ms` median and `Scene::build <= 2.0 ms` median (reporting `Session::dispatch` separately).

### 5.3 Multi-Page Schema v6, Commands & UI (`M2a-3`, `M2a-4`)
**Schema v6 (`crates/kyanbasu-core/src/model.rs`, `file.rs`):**
```rust
pub type PageId = String; // valid_id ^[A-Za-z0-9_-]{1,64}$, allocated as "p<N>" via next_id

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub id: PageId,
    pub name: String,
    pub roots: Vec<NodeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>, // "#rrggbbaa", None => workspace default #f5f5f5ff
}
// Document replaces `pub roots: Vec<NodeId>` with `pub pages: Vec<Arc<Page>>` (non-empty).
// On-disk JSON v6: document.pages: [{ id, name, background?, children: [NestedNode...] }]
```

**Commands (all default-deny controller-only; document commands undoable):**

| Command (JSON `type`) | Gate / Undo | Semantics & Errors |
|---|---|---|
| `set_active_page { id }` | `editor_only`, no undo | Switches `EditorState.active_page`; saves/restores `PageView { camera, selection, expanded }`; commits idle `text_edit`; returns `Busy` during open gesture or IME composition; increments `seq`, clears `hover`/draft. `NotFound` if missing. |
| `create_page { id?, name?, index?, background? }` | Document, undoable | Inserts empty page at `index` (default end), validates unique `id` & color. Does not auto-switch active page unless UI batches `set_active_page`. Returns `created_ids: [page_id]` or dedicated page creation metadata. |
| `rename_page { id, name }` | Document, undoable | Non-empty trimmed name `<= 128` chars (`Validation { path: "name" }`). |
| `reorder_page { id, index }` | Document, undoable | Moves page to 0-based `index` after removal (`Validation { path: "index" }`). |
| `duplicate_page { id, new_id?, name? }` | Document, undoable | Deep-clones page roots with fresh `NodeId`s; remaps internal `Instance -> Main` links copied together, preserves external `Instance -> Main` references to mains on other pages. |
| `delete_page { id }` | Document, undoable | Rejects last page (`Validation { path: "page" }`); runs `guard_delete` across page roots (rejects with `Validation { path: "component" }` if any main has a live instance on another page); retires deleted node IDs and `PageId`; switches `active_page` to nearest survivor if active page deleted. |
| `set_page_background { id, color? }` | Document, undoable | Sets/clears `#rrggbbaa` canvas background for that page. |
| `move_nodes { ids, parent, page?, index?, preserve_world? }` | Document, undoable | Extended with optional `page: Option<PageId>` (used when `parent: None` to move top-level nodes across pages; rejected if `parent: Some(p)` is on a different page than `page`). Preserves live `Instance <-> Main` references across pages. |

**Root creation commands (`create_node`, `create_instance`, `paste_nodes`, `import_image`):** Accept optional `page: Option<PageId>` (defaults to `active_page` when `parent: None`; rejects mismatch when `parent: Some(p)` belongs to a different page).

**UI (`M2a-4`):**
- Collapsible `Pages` section at the top of `src/panels/Layers.tsx`: shows ordered pages, active highlight, `+` button (`create_page` + `set_active_page`), double-click inline rename (`rename_page`), drag or up/down reorder (`reorder_page`), delete action (`delete_page`, surfacing U7 component error in toast), all mutating controls disabled on `!canEdit()`.
- Empty-selection `Inspector` shows a `Page` section with Background color swatch (`set_page_background`).
- `Components` sidebar shows each main's page badge; `Go to Main Component` (`src/store/editor.ts:241-244` `[V]`) dispatches `[set_active_page, set_selection, zoom_to_fit]` (if viewer mode & main is on another page, disabled with tooltip when U1 is controller-only, or enabled if main is on active page!).
- `bridge.rs`: invalidate `layers` and `inspector` signals whenever `active_page` changes even at identical `rev` (`[V]` Astra catch on `bridge.rs:114-180`).

### 5.4 Desktop Editing Ergonomics (`M2a-5`, `M2a-6`)
1. **Clipboard Fragment Codec (`crates/kyanbasu-core/src/clipboard.rs`):**
   - Wire format: `"KYAN/1 "` + newline-safe JSON `{ "format": "kyanbasu.fragment", "version": 1, "source_doc": doc.id, "origin": { "x", "y" }, "roots": [...], "nodes": [...], "images": { "sha256:...": "base64..." } }`.
   - Cap: **`8 MiB`** serialized UTF-8 envelope (fail visibly without corrupting OS clipboard if exceeded).
   - **`Session::copy_nodes(ids)`** (pure read-only query, also MCP `copy_nodes`): serializes `top_level(ids)` in painter order, computes shared world AABB origin, embeds only referenced `ImageStore` blobs.
   - **`Command::PasteNodes { fragment, page?, parent?, at?, offset? }`** (undoable, default-deny gate):
     - Validates strict schema, finite geometry, depth `<= MAX_DEPTH`, node count cap (`<= 10_000`), and image hashes/dimensions (images prepared outside lock via `PreparedImage`!).
     - Allocates fresh `NodeId`s, remaps internal `parent`/`children`/`source`/`overrides` keys.
     - **Instance handling (U3):** Reconnect to a copied main or a surviving same-document main. Otherwise detach the instance and all nested instances to editable frames, preserving resolved appearance and counting each conversion. When the outer pair stays live, retain remapped source links on converted inner frames and their descendants. Resolve root rotation after inserting all pasted mains regardless of painter order.
     - Placement: explicit `at` (e.g. context menu `Paste Here`) places group top-left at `at`; repeated same-page `Cmd+V` offsets by `(+16, +16)` logical points; cross-page / cross-doc `Cmd+V` centers at viewport center. Selects newly created roots.
   - **Cut:** Copies first; deletes ONLY after `Clipboard.writeText` resolves without error and `(rev, selection, canEdit)` are unchanged.
2. **Focus-Reactive `Edit` Menu & Paste Priority (`src/store/menu.ts`, `src/store/editor.ts`):**
   - Track `textInputFocused()` signal across `<InlineSink>` and all Inspector `<Input>` fields.
   - When `textInputFocused() == true`: `Edit` menu emits `{ role: "cut" }`, `{ role: "copy" }`, `{ role: "paste" }` (`[V chrome.rs:2131-2158]`) so native text editing works seamlessly.
   - When `textInputFocused() == false`: `Edit` menu emits custom canvas `{ label: "Cut"/"Copy"/"Paste"/"Duplicate", shortcut: "cmd+x"/"cmd+c"/"cmd+v"/"cmd+d", disabled: !canEdit() ... }`.
   - **Canvas `Paste` priority (`[V system.rs:1701-1788]`):**
     1. `Clipboard.readText()` starts with `"KYAN/1 "` -> `paste_nodes`
     2. *(M2c)* `Clipboard.readText()` trimmed starts with `<svg` -> `import_svg`
     3. `Clipboard.readFiles()` returns local `.png`/`.jpg`/`.jpeg` (or `.svg` in M2c) file URLs -> async `import_image` batch (skip unsupported files and stop on any nonempty file list to avoid pasting Finder icons or filenames).
     4. `Clipboard.readImage()` returns PNG/JPEG data URL -> async `import_image`
     5. Non-empty plain text (per §12 U2) -> `CreateNode { kind: Text, sizing: AutoWidth }` at viewport center.
3. **Finder Drag-Drop (`App.tsx`, `src/store/editor.ts`):**
   - Attach `onFileDragEnter`, `onFileDragLeave`, `onFileDrop` directly on `<Canvas>` (`[V T/nsh/types.d.ts:1074-1079]`).
   - Show subtle drop highlight overlay ONLY when `canEdit()` and dragged URIs/MIME hints include PNG/JPEG (or SVG in M2c).
   - On drop: validate `file://` local paths only (reject remote URLs, symlinks/directories, malformed percent-encoding); subtract `canvasRef.measure()` origin from `e.pagePosition` before `camera.view_to_world` (fallback to viewport center if `pagePosition` absent); decode via async `PreparedImage` worker; commit all valid dropped images in one undoable batch staggered by `(+24, +24)` points.
4. **Right-Click Context Menu & Z-Order (`M2a-6`):**
   - New undoable Z-order commands (explicit `ids`, default-deny gate): `bring_to_front { ids }`, `bring_forward { ids }`, `send_backward { ids }`, `send_to_back { ids }` (with shortcuts `Opt+Cmd+]`, `Cmd+]`, `Cmd+[`, `Opt+Cmd+[`, respecting parent sibling bounds and rejecting locked/instance-descendant structural moves).
   - `<Canvas onContextMenu>`: sends `e.position` (view-local) to Rust `hit_test(space=view)` — if hit node is NOT in current selection, dispatches `set_selection { ids: [hit], mode: replace }` (preserving existing multi-selection when right-clicking inside it; clearing or keeping background menu on empty canvas). Opens `Menu.popup(items, e.pagePosition)` (`[V desktop.d.ts:270]`) with: Cut, Copy, Paste Here, Duplicate, Delete, Z-Order submenu, Group/Ungroup, Create Component / Create Instance / Go to Main / Detach / Reset Overrides. All mutating items disabled on `!canEdit()`.

### 5.5 M2a Tests & Acceptance
- **Core (`engine.rs`, `input.rs`, `images.rs`):** v1–v5 -> v6 migration & round-trip; `m1d-v5.kyan` fixture; future version rejection; all M1c/M1d debt regressions; R12 differential full-oracle proptest + `--release` `components_10k` (`normalize <= 0.5 ms`, `Scene::build <= 2.0 ms`); multi-page CRUD, cross-page instance sync, U7 `delete_page` guard, global undo with `hint_page` auto-switch, gate triple on every new command; `PreparedImage` Stop+Save race barrier test; clipboard fragment round-trip, 8 MiB cap, cross-doc instance auto-detach, z-order commands.
- **Render (`kyanbasu-render`):** M1c cropped-vs-full `Op::Push`/`Op::Shadow`/`Op::Backdrop` scissor pixel test at 1×/2×.
- **Agent E2E (`kyanbasu-agent/tests/e2e.rs`):** `list_pages`, `get_document(page)`, `copy_nodes`, `paste_nodes`, cross-page component batch, CLI `--cli call dispatch` checks, `docs/agent-api.md` updated.
- **Headless UI (`App.test.tsx`):** Pages strip CRUD + U7 toast + viewer disablement; same-rev page switch refreshes Layers; focus-reactive `Edit` menu; `app.rightClick` + `app.chooseMenuItem`; `app.dropFiles`; tagged clipboard copy/paste.
- **Live macOS Verification (`M2a-7`):** Physical Finder drag-drop, Finder `Cmd+C` image file paste (verifying real image, not TIFF icon!), live `Menu.popup` placement, `<InlineSink>` / Inspector copy-paste isolation, large 20+ MiB async image decode without UI freeze.

---

## 6. M2b Architecture Decisions (Precision Tools & Advanced Visuals — Schema v7)

1. **`flip_x` / `flip_y` (`O(2)` Transform Foundation — lands first in M2b):**
   - `NodeInit` gains `flip_x: bool`, `flip_y: bool` (omitted when false). `local(n) = T(cx, cy) · R(θ) · S(sx, sy) · T(-w/2, -h/2)`.
   - Add `Affine::scale`, `Affine::det`, and `Affine::decompose_o2() -> (f64, bool)` (`det < 0 => ((-b).atan2(-a).to_degrees(), true)`). Route reparent (`move_nodes preserve_world`), `ungroup_nodes`, multi-selection box (`snapshot.rs:469`), `rotated_resize_patch` (`tools.rs:913`, multiplying by `S(sx, sy)` `[V]`), and quantized world-angle resize cursors (`canvas.rs:29` `[V]`) through `O(2)`.
   - Command: `flip_nodes { ids, axis: horizontal | vertical }` (`Shift+H`, `Shift+V`), mirroring world centers across selection center for multi-selections. Text glyphs visually mirror under `O(2)` (0 shader cost).
2. **Classic Constraints (`crates/kyanbasu-core/src/constraints.rs`):**
   - `Constraints { horizontal: Start | End | Both | Center | Scale, vertical: Start | End | Both | Center | Scale }` (default `Start`/`Start`).
   - Command: `set_constraints { ids, horizontal, vertical }`; Inspector pin diagram + dropdowns (disabled with explanation on Auto Layout flow children).
   - Applies to direct children when a `Frame` or `Instance` resizes. In Auto Layout only `Absolute` children participate (`ignore_constraints: bool` on `UpdateNode` for `Cmd`-bypass during handle drag). Instance sync projects inherited geometry top-down from each source parent’s size to the corresponding copy’s size, respecting explicit overrides. Bypass pins only divergent geometry fields.
   - Evaluates from `draft.gesture_start` baseline during interactive resize gestures (preventing `0.01pt` clamp collapse, D10), and from previous settled state for scripted/Inspector/MCP resizes, recursing outer-to-inner for nested frames without recording derived moves as component overrides.
3. **Smart Guides, Snapping, Rulers & Frame Layout Grids (`crates/kyanbasu-core/src/snap.rs`):**
   - View-only command `set_view_options { snapping?, smart_guides?, snap_grids?, show_rulers?, show_layout_grids? }` (`changes_view() = true`; shortcuts `Shift+R` rulers, `Ctrl+G` layout grids). Read-only MCP `query_snap`.
   - Snap index built at drag begin on active page (excluding moving roots/descendants, hidden/clipped nodes; preferring siblings, parent frame edges, visible layout grids, and persistent `Page.guides`). Tolerance `5.0 / zoom` attach, `8.0 / zoom` release hysteresis; `Cmd` held after press bypasses snapping. Equal-spacing detection across adjacent non-overlapping siblings with transverse interval overlap. Flow reorder always takes precedence over geometric snapping.
   - `Frame.layout_grids: Vec<LayoutGrid>` (`Uniform { id, size, offset, color, visible }`, `Columns` / `Rows { id, count (1..=256), gutter, margin, align: Start|Center|End|Stretch, size?, color, visible }`) via `set_layout_grids { id, grids }`.
   - Persistent `Page.guides: Vec<RulerGuide { id, axis, position }>` (per §12 U4) via `set_page_guides` / dragging from the 20pt GPU ruler strip.
   - All overlays rendered in the 1× GPU overlay pass (D7), automatically excluded when `opts.overlays == false`.
4. **Unified `effects` Stack & W3C 16 Blend Modes:**
   - `NodeInit` replaces `shadow`/`layer_blur`/`background_blur` with `effects: Vec<Effect>` (`<= 16`, max 1 `LayerBlur`, max 1 `BackgroundBlur`, each carrying stable `id: String` — D9) and adds `blend_mode: BlendMode` (`PassThrough` default on containers, `Normal` on leaves — U5).
   - Command: `set_effects { id, effects }` (plus `update_node { blend_mode }`); Inspector `+`/reorder/eye/delete UI.
   - **Hybrid Inner Shadow (D5):** Analytic `KIND_INNER_SHADOW = 8u` (`_pad[0..2]` offset, `0` extra passes, `max_abs_diff = 0.809/255` `[V]`) for SDF shapes; rasterized `1 - G_σ * erode(M, spread)` sharing 1 `orig_mask` per node for `Path`/`Text`/`Image`.
   - **W3C 16 Blend Modes:** Exact premultiplied shader (`effects.wgsl`, `0` `rgb > a` violations across `1,024` tests `[V]`), using `copy_texture_to_texture` tight AABB backdrop copy on `Op::Pop`, preserving the 1×/4× direct fast path when all nodes are `Normal`/`PassThrough`.
   - **M2b Acceptance:** Offscreen Metal pixel tests for `det = -1` (SDF/lyon/clip/text), analytic vs raster InnerShadow, all 16 W3C Blend Modes against independent CPU reference (both BGRA & RGBA targets, 1× & 2×), constraints gesture round-trip without clamp collapse, smart guide hysteresis & flow priority, overlay-free exports, and `v6 -> v7` migration.

---

## 7. M2c Architecture Decisions (Rich Text Spans, Color Emoji, SVG & Export Presets — Schema v8)

1. **Rich Text Spans (`NodeKind::Text`):**
   - Keeps `content: String` and adds `spans: Vec<TextSpan { start: usize, end: usize, style: TextSpanStyle }>` (canonical sorted, non-overlapping, coalesced, capped at `4,096` spans) plus node-level `italic: bool`, `underline: bool`, `strikethrough: bool`.
   - `TextSpanStyle`: optional `font_family`, `font_size`, `font_weight`, `italic`, `underline`, `strikethrough`, `letter_spacing`, `line_height`, `color` (`#rrggbbaa`).
   - Uses already-locked `unicode-segmentation = "=1.14.0"` (`+0` crates `[V]`) to enforce extended grapheme cluster boundaries on `format_text { id, start, end, style }` and caret/selection movement (preventing mid-ZWJ splits `[V]` Astra probe). `EditText` preserves scalar compatibility, splices spans automatically, and inherits left-neighbor/pending typing style.
   - `TextService::shaped` feeds `spans` into `parley 0.14.0` `ranged_builder` (`Brush = [u8; 4]` `[V text.rs:11]`), hashing canonical spans into `LayoutKey`. Same-node canvas click/drag uses `Cursor::from_point` (fixing M1b's no-op same-node click `[V C/tools.rs]`), supporting double-click word and triple-click line selection.
   - Decorations extract `gr.style().underline`/`strikethrough` and place local-space `SHAPE` bars at **`y = gr.baseline() - offset`** (`[V]` Carbon Probe 3 y-up `FontMetrics` discovery).
   - UI: Inspector mixed-state typography controls + `Cmd+B` / `Cmd+I` / `Cmd+U` inside `<InlineSink>` dispatching `format_text` on active range (blocked during IME composition; atomic `OverrideField::TextSpans` on component instances).
2. **Color Emoji Dual-Slot Atlas (`kyanbasu-render`):**
   - `@group(1)` adds `@binding(2) var colorAtlas: texture_2d<f32>` (`Rgba8Unorm`, lazy `1024²` pages with `1×1` placeholder, shared byte budget with `R8Unorm` mono pages — D6).
   - `swash 0.2.11` requests `&[Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit), Source::Outline]` under `Format::Alpha`, branches strictly on `image.content`: `Content::Mask` -> R8 mono atlas; `Content::Color` -> RGBA8 color atlas at `bin = 0`. Preserve premultiplied `ColorOutline` (COLRv0) pixels and premultiply straight `ColorBitmap` (sbix/CBDT) channels with `(c * a + 127) / 255`.
   - Single-batch rendering of shapes + mono glyphs + `COLOR_GLYPH` + decorations verified on Metal (`[V]` Probe 3), with mask-mode alpha output for emoji shadows.
3. **SVG Export & Editable SVG Import + Export Presets (`crates/kyanbasu-core/src/svg/`):**
   - **SVG Export (`export_svg`, zero new crates):** Deterministic pure-Rust XML writer. `transform="matrix(a b c d e f)"` preserves rotation+flips; asymmetric radii use `path::outline`; `StrokeAlign::Inside` emits `<clipPath>` + `2×` width and `Outside` emits `<mask>` + `2×` width; gradients emit `gradientUnits="userSpaceOnUse"` (matching `scene.wgsl:207-211` `[V]`); multi-fills stack `<use>`; clips/blends/effects map to `<clipPath>`, `mix-blend-mode`, `<filter>` (`feMorphology`/`feGaussianBlur`/`feOffset`/`feComposite`), and CSS `backdrop-filter`; text emits semantic `<text>`/`<tspan>` by default plus optional `outline_text: bool` (`swash` outlines + inline PNG `<image>` for color emoji). Returns structured fidelity `warnings`.
   - **SVG Import (`import_svg`, `roxmltree = "=0.21.3"` + `svgtypes = "=0.16.2"` per U6):** Bounded worker parse outside lock (`<= 8 MiB`, `<= 50k` XML nodes, depth `<= 48`, `MAX_USE_DEPTH = 16`, hard-reject DTD/entities/scripting/external URLs/`foreignObject` even in `skip_unsupported` mode). Preserves editable `<svg>`->`Frame`, `<g>`->`Group`, `<rect>`->`Rectangle` (with radii), `<circle>`/`<ellipse>`->`Ellipse`, `<path>`/`<polygon>`/`<polyline>`/`<line>`->`Path`, `<text>`/`<tspan>`->`Text`+`spans`, local `<defs>` gradients/clips/`<use>`. Bakes skewed/non-uniform transforms into `Path` geometry via `kurbo::Affine`. Wired into `Insert -> SVG…`, Finder `.svg` drop, clipboard `<svg>` paste, and MCP `import_svg` (`AgentKind::Acp` `path` -> `user_only`).
   - **Export Presets (`NodeInit.export_presets: Vec<ExportPreset>`, `<= 16`):** `{ id, format: Png | Svg, scale (0.5..=8.0), suffix, outline_text? }` via `set_export_presets { id, presets }`, Inspector `Export` panel, and `export_batch` MCP tool (single pinned revision, sanitized filenames, case-folded collision preflight, atomic temp+rename, `AgentKind::Acp` `user_only`).
   - **M2c Acceptance:** `lockdiff.py` exact `+1/-0` (or `+0/-0`) & single `wgpu 30.0.2`; Metal 1-draw rich text + Apple Color Emoji + underline/strikethrough pixel tests (1×/2×, transparent edges, emoji shadow); ZWJ grapheme cursor & live IME tests; SVG export/import round-trip & malicious-input security tests; batch export collision/atomic-write/ACP-denial tests.

---

## 8. M2d Architecture Decisions (Variables & Modes + Component Sets / Variants — Schema v9)

1. **Design Tokens / Variables & Modes:**
   - `Document.variables: Arc<VariableStore>` (`collections: Vec<VariableCollection>`, `variables: BTreeMap<VariableId, Variable>`). History `Entry` adds `variables: Option<[Arc<VariableStore>; 2]>` (O(1) pointer swap).
   - Types: `Color("#rrggbbaa")`, `Number(f64)`, `String(String)`, `Boolean(bool)`, plus typed `Alias(VariableId)` (cycle-checked `<= MAX_ALIAS_DEPTH = 16`).
   - Modes: `VariableCollection { id, name, modes: Vec<VariableMode>, default_mode: ModeId }`. Mode switching via `Page.mode_overrides` and `NodeInit.mode_overrides` (`BTreeMap<CollectionId, ModeId>`), inherited down the ancestor tree (closest override wins -> `collection.default_mode`).
   - Bindings: `NodeInit.bindings: BTreeMap<BindTarget, VariableId>` using typed `BindTarget` (`FillColor(usize)`, `StrokeColor`, `EffectColor(EffectId)`, `Width`, `Height`, `MinWidth`, `MaxWidth`, `MinHeight`, `MaxHeight`, `CornerRadius(usize)`, `Opacity`, `StrokeWidth`, `FontSize`, `LineHeight`, `LetterSpacing`, `LayoutGap`, `LayoutCounterGap`, `LayoutPadding(usize)`, `TextContent`, `Visible`). Reject binding `String` variable to a `Text` node with non-empty `spans` (unless spans cleared, D12). Direct `update_node` on a bound property auto-unbinds that property.
   - Commands: `create_variable_collection`, `update_variable_collection`, `delete_variable_collection`, `upsert_variable`, `delete_variable` (detaches bindings leaving last resolved values per U8, undoable), `set_mode_override { target: Page | Node, collection, mode? }`, `bind_variable { ids, target, variable }`, `unbind_variable { ids, target }`.
   - Resolution runs in Normalize Pass 5 (§4.3), skipped in O(1) when `variables.is_empty()`.
2. **Component Sets, Variants & Component Properties:**
   - **Frame-backed Component Set (D13):** `Frame` gains `component_set: Option<ComponentSetDef { description, variant_axes: Vec<VariantAxis>, default_variant: NodeId, properties: BTreeMap<PropId, ComponentPropDef> }>`. Direct children MUST be Main Component `Frame`s (`ComponentDef.variant_values: BTreeMap<String, String>`) with unique complete tuples across `variant_axes`. Standalone Main Components may also define `ComponentDef.properties`.
   - **Component Properties:** `Boolean { name, default }`, `Text { name, default }`, `InstanceSwap { name, default: NodeId, preferred: Vec<NodeId> }`. Main descendants bind via `prop_bindings: BTreeMap<PropTarget /* Visible | TextContent | InstanceComponent */, PropId>`. Single-writer rule: direct `update_node` on an exposed property target on an instance returns a `Validation` hint directing to `set_instance_property`.
   - **Variant Switching & Override Preservation:** `NodeKind::Instance` keeps `component: NodeId` (pointing to the active variant Main `Frame`) and adds `prop_values: BTreeMap<PropId, ComponentPropValue>`. `set_instance_variant { id, values, on_unmapped?: "drop" | "reject" }` switches `Instance.component` to the matching variant and transfers overrides via 3-tier matching: (1) `PropId` bindings (100% deterministic), (2) explicit `slot_id: Option<String>` match, (3) unambiguous `(name, kind)` fallback, returning unmapped key diagnostics.
   - Commands: `create_component_set`, `update_component_set`, `delete_component_set` (guarded by U7), `define_component_property`, `remove_component_property`, `set_instance_variant`, `set_instance_property`, `reset_instance_properties`.
   - **M2d Acceptance:** Light/Dark container mode switch across pages & nested swapped instances with `Arc::ptr_eq` idempotence; alias diamond & cycle rejection; `InstanceSwap` cycle & depth `> 48` rejection; variant swap override survival & undo; 10k R12 perf re-verified `<= 0.5 ms`; full M2 unlocked macOS live GUI verification sign-off.

---

## 9. Phase Plan (M2a → M2b → M2c → M2d)

| Phase | Schema & Fixture | Pillars & Scope | Depends On | Lockdiff | Key Acceptance Gates |
|---|---|---|---|---|---|
| **M2a** | **v6** (`m1d-v5.kyan`) | **Pillar 1** (M1c/M1d/live debt, R12 `<= 0.5 ms` indexed normalize, async `PreparedImage` decode) + **Pillar 2** (Multi-Page, cross-page components, U7 page-delete guard) + **Pillar 3** (Clipboard `KYAN/1` copy/cut/paste, image paste & Finder drop, right-click `Menu.popup`, focus-reactive `Edit` menu, z-order) | M1 (`93e6c94`); §12 **U1–U3** | `+0 / -0` (frozen) | 4 standard gates green; `m0-v1`..`m1d-v5` migrate to v6; `--release` `components_10k` normalize `<= 0.5 ms` & `Scene::build <= 2.0 ms`; cross-page component + clipboard + drop + context menu headless & live macOS verification. |
| **M2b** | **v7** (`m2a-v6.kyan`) | **Pillar 5** (`flip_x`/`flip_y` `O(2)` transforms, Classic Constraints w/ `gesture_start` baseline, unified `effects: Vec<Effect>` stack w/ hybrid analytic+raster InnerShadow, W3C 16 Blend Modes + `PassThrough`) + **Pillar 4** (Smart Guides, alignment/equal-spacing Snapping, 20pt GPU Rulers + `Page.guides`, Frame Layout Grids) | M2a (active page, `Page` struct, R12 index); §12 **U4–U5** | `+0 / -0` (frozen) | Offscreen Metal pixel tests (16 W3C blends vs CPU ref, analytic vs raster InnerShadow, `det = -1` SDF/lyon/clip/text, 1× fast-path preserved); constraints gesture non-collapse; smart guides & grid tests; overlay-free export; v1–v6 -> v7 migration. |
| **M2c** | **v8** (`m2b-v7.kyan`) | **Pillar 6** (Rich Text `spans` via Parley 0.14, `unicode-segmentation` grapheme safety, inline `Cmd+B/I/U` & Inspector toolbar, underline/strikethrough, dual-slot premultiplied `Rgba8Unorm` Color Emoji atlas) + **Pillar 7** (High-fidelity SVG Export, editable `roxmltree`+`svgtypes`+`kurbo` SVG Import, Export Presets & `export_batch`) | M2b (`effects`, `blend_mode`, `flip` included in SVG export/import); §12 **U6–U7** | **`+1 / -0`** (`svgtypes 0.16.2`, or `+0/-0` per U6), single `wgpu 30.0.2` | Metal 1-draw rich text + Apple Color Emoji + decoration pixel tests; ZWJ grapheme & live IME verification; SVG export/import round-trip & malicious-SVG security tests; `.svg` paste/drop; `user_only` path guards; v1–v7 -> v8 migration. |
| **M2d** | **v9** (`m2c-v8.kyan`) | **Pillar 8** (Variables & Modes `Color`/`Number`/`String`/`Boolean` + aliases + Page/Frame `mode_overrides` + Pass 5 write-through; Frame-backed Component Sets / Variants + `Boolean`/`Text`/`InstanceSwap` properties) + **Full M2 Live Desktop Verification** | M2a (`Page`, `DocIndex`), M2b (`effects` IDs), M2c (rich-span string guard); §12 **U8–U9** | `+0 / -0` (frozen) | Light/Dark cross-page & nested-instance mode switches; `Arc::ptr_eq` idempotence; variant swap override transfer; cycle rejection; R12 10k re-verified `<= 0.5 ms`; unlocked macOS live GUI verification sign-off. |

**Rationale for Phase Ordering:**
- **M2a first** fixes R12 and lands `Document.pages` + async `PreparedImage` before any new node properties, rendering passes, or design-system layers — so M2b–M2d all inherit fast 10k normalization, active-page `Scene::build`, and `Page` metadata storage (`guides`, `mode_overrides`).
- **M2b before M2c** ensures M2c's SVG Exporter and Importer handle `effects`, `blend_mode`, and `flip_x`/`flip_y` on the first pass instead of rewriting SVG serialization twice.
- **M2d last** lets Variables bind cleanly to the final M2 property surface (`effects` IDs, `Page.mode_overrides`, rich-text guard) and builds Component Sets/Variants on top of the indexed Pass 4 engine.

---

## 10. M2a Serial Node Breakdown (`<= 120 min` / Node)

Each node runs serially in the workspace root, leaves all 4 gates green (`cargo test --workspace --locked`, native `cargo test --locked`, `nsh check`, `nsh test`), preserves both `Cargo.lock` files byte-identical to `7afe402`, updates `docs/agent-api.md` for every new command/query, and commits cleanly.

| Node | Scope | Exact Files & Sections | Exit Tests & Verification |
|---|---|---|---|
| **`M2a-0`** `m2a-foundation-debt` | Copy M2 ADR & council docs to `docs/`; capture `m1d-v5.kyan` on untouched v5 writer; fix all M1c/M1d/live review non-blocking debt items (§5.1 items 1–3). | `docs/m2-architecture.md`, `docs/research/m2/*`, `crates/kyanbasu-core/tests/fixtures/m1d-v5.kyan`, `crates/kyanbasu-core/src/{image,model,paint_edit,document,components,text,tools}.rs`, `crates/kyanbasu-render/src/scene/effects.rs`, `src/panels/Inspector.tsx`, `src/store/{editor,menu}.ts` (§5.1). | Real `m1d-v5.kyan` round-trip; `Inside` miter test; JPEG `image.dimensions`; cropped-vs-full Metal `Op::Push`/`Op::Backdrop` pixel test; `BooleanNodes` Hug Frame, nested detach overrides, flow X/Y suppression, Fill Group resize, Instance Inspector & `eligibleComponent` tests. |
| **`M2a-1`** `m2a-r12-index-normalize` | Derived `DocIndex` (`source_to_copies`, `component_to_instances`, `root_flags`), write-site `DirtySet`, incremental dirty-source leaf propagation, guarded `originals` capture, scoped `path::refit` / `measure_leaves` (§5.2). | `crates/kyanbasu-core/src/{document,components,layout,session}.rs`, `crates/kyanbasu-core/tests/engine.rs`, `crates/kyanbasu-core/src/snapshot.rs` (§4.3, §5.2). | Differential full-oracle proptest (identical JSON, `changed_ids`, `Arc::ptr_eq`); `--release` `components_10k` normalize `<= 0.5 ms` median & `Scene::build <= 2.0 ms` median (51 samples, raw timings recorded). |
| **`M2a-2`** `m2a-async-images` | `PreparedImage(hash, Arc<ImageData>)` ticketed commit eliminating `session.rs:451` `.expect("just inserted")` race; `pub async fn Kyanbasu::import_image` & `load_image` off-thread decode with generation/epoch/page checks (§5.1 item 4). | `crates/kyanbasu-core/src/{image,session}.rs`, `crates/kyanbasu-agent/src/tools.rs`, `ext/kyanbasu-native/src/bridge.rs`, `src/store/editor.ts`, `crates/kyanbasu-core/tests/images.rs` (§5.1.4). | Stop+Save race barrier test; stale generation/epoch/control-transfer rejection test with zero blob leak; `App.test.tsx` async image pick/replace test. |
| **`M2a-3`** `m2a-multipage-core-mcp` | Schema `CURRENT_VERSION = 6`, `Page`, `Document.pages`, `v5_to_v6` migration (`m0-v1`..`m1d-v5`), page commands (`create_page`, `rename_page`, `reorder_page`, `duplicate_page`, `delete_page` w/ U7 guard, `set_page_background`, `set_active_page`, cross-page `move_nodes`), `Entry` page snapshots + `hint_page` auto-switch, active-page `Scene::build` cache key `(doc_ptr, active_page)`, per-page `PageView`, MCP `list_pages` + `page?` filters (§5.3). | `crates/kyanbasu-core/src/{model,file,document,components,history,snapshot,session,command}.rs`, `crates/kyanbasu-agent/{src/tools.rs,tests/e2e.rs}`, `crates/kyanbasu-core/tests/engine.rs`, `docs/agent-api.md` (§4.1, §4.2, §5.3). | v1–v5 -> v6 migration matrix; future version rejection; cross-page instance sync & `delete_page` U7 guard; global undo `hint_page` auto-switch; gate triple on every new command; agent e2e multi-page & CLI tests. |
| **`M2a-4`** `m2a-multipage-ui` | Bridge `pages` & `activePage` signals (invalidating Layers/Inspector on same-rev page switch); collapsible `Pages` section in `Layers.tsx`; empty-selection page background picker in `Inspector.tsx`; page badges in `Components` list + cross-page `Go to Main`; `!canEdit()` gating (§5.3). | `ext/kyanbasu-native/src/bridge.rs`, `src/store/editor.ts`, `src/panels/{Layers,Inspector}.tsx`, `src/App.test.tsx` (§5.3). | `App.test.tsx` multi-page add/rename/reorder/delete/U7-toast/switch tests, same-rev Layers refresh test, and viewer `!canEdit()` disablement tests. |
| **`M2a-5`** `m2a-clipboard-core-ui` | `clipboard.rs` (`KYAN/1` codec, 8 MiB cap, `copy_nodes` query/MCP tool, `paste_nodes` command with ID remap, same-doc live instance vs cross-doc auto-detach, embedded `PreparedImage` hydration, smart offset/center); focus-reactive `Edit` menu (`{ role }` vs canvas Cut/Copy/Paste/Duplicate); paste priority `readText (KYAN/1) -> readFiles -> readImage -> plain text` (§5.4.1–2). | `crates/kyanbasu-core/src/{clipboard.rs,command.rs,document.rs,session.rs}`, `crates/kyanbasu-agent/src/tools.rs`, `ext/kyanbasu-native/src/bridge.rs`, `src/store/{editor,menu}.ts`, `src/App.tsx`, `src/App.test.tsx`, `docs/agent-api.md` (§5.4.1–2). | Clipboard round-trip, 8 MiB rejection, cross-doc instance auto-detach, cut failure rollback, gate triple; `App.test.tsx` focus-reactive `Edit` menu (`<InlineSink>` & Inspector isolation) and tagged JSON copy/paste tests. |
| **`M2a-6`** `m2a-drop-context-zorder` | Z-order commands (`bring_to_front`, `bring_forward`, `send_backward`, `send_to_back` + shortcuts); `<Canvas onFileDragEnter/Leave/Drop>` with measured origin -> world conversion & async multi-image batch placement; `<Canvas onContextMenu>` hit-select promotion + `Menu.popup(items, e.pagePosition)`; `docs/agent-api.md` & `docs/architecture.md` M2a closeout (§5.4.3–4). | `crates/kyanbasu-core/src/{command,document,tools}.rs`, `src/store/{editor,menu,context_menu.ts}`, `src/App.tsx`, `src/App.test.tsx`, `docs/agent-api.md`, `docs/architecture.md` (§5.4.3–4). | Z-order unit/gate/undo tests; `App.test.tsx` `app.rightClick`, `app.chooseMenuItem`, `app.dropFiles` (coordinate conversion, multi-file stagger, invalid URI rejection, viewer disablement); all 4 gates green. |
| **`M2a-7`** `m2a-live-verify` | Unlocked macOS desktop live verification (`apple-ship dev` + `cua-driver` + real external MCP/CLI + ACP panel): multi-page switching & cross-page component edit, physical Finder image drop, Finder `Cmd+C` image paste (confirming TIFF icon trap defeated), live `Menu.popup`, `<InlineSink>` copy/paste isolation, large async image decode responsiveness, final release 10k bench sign-off. | `docs/reviews/m2a-live-verify.md` (plus regression tests for any live defects fixed). | Real live pass ledger (or honest `blocked` if host locked — never simulated); zero blocking findings; lockfiles still byte-identical to `7afe402`. |

---

## 11. Risks & Mitigations

| # | Risk | Severity | Mitigation |
|---|---|---|---|
| **R1** | **macOS Finder pasteboard `public.tiff` icon trap `[V system.rs:1701-1788]`:** Calling `Clipboard.readImage()` before `readFiles()` pastes the Finder file icon instead of the actual image file. | High | Strictly order canvas paste `readText (KYAN/1) -> readText (<svg>) -> readFiles -> readImage -> plain text`. Verify live with physical Finder `Cmd+C` in `M2a-7`. |
| **R2** | **macOS AppKit `Edit` menu shortcut hijack `[V chrome.rs:2131-2158]`:** Static custom `cmd+c/x/v` steals shortcuts from focused `<Input>`/`<InlineSink>`, while static `{ role }` dims on `<Canvas>`. | High | Reactive `Edit` menu switching to `{ role }` whenever any text `<Input>` or `<InlineSink>` holds focus, and custom canvas handlers otherwise; tested both headlessly and live in `M2a-5`/`M2a-7`. |
| **R3** | **`nsh 0.10.1` integrated `<Canvas>` `onFileDrop` / `onContextMenu` coordinate or propagation discrepancy `[U]`:** Astra verified routing on headless JS `gpuView`, not yet on live Rust `Canvas` with sidebars + Retina zoom. | Medium | Validate `canvasRef.measure()` origin subtraction in `M2a-6` headless tests and `M2a-7` live Finder drop; fallback wrapper `<View>` around `<Canvas>` if Rust `ComponentHostProps` propagation hits any AppKit edge. |
| **R4** | **`DocIndex` staleness across undo/redo, open, or complex batches (M2a R12).** | High | Invalidate/rebuild on structural edits, `Open`, and `Undo`/`Redo`; enforce differential full-oracle proptest in `M2a-1` asserting bit-exact parity with unindexed `normalize`. |
| **R5** | **R12 `Session::dispatch` full-path overhead beyond `normalize` (`b0f80a5`: `5.7–6.7 ms` vs `normalize` `2.6 ms` `[V]`).** | Medium | Report `normalize`, `Scene::build`, and full `Session::dispatch` separately in `M2a-1`. If `Document::validate()` dominates `Session::dispatch` on 10k edits, optimize `validate()` to skip re-validating `Arc::ptr_eq` unchanged nodes against the prior validated `Arc<Document>`. |
| **R6** | **`det < 0` flip math bugs (`geometry.rs:94`, `tools.rs:913`, `canvas.rs:29` `[V]`).** | High | Route ALL angle/reparent/resize/cursor math through `Affine::decompose_o2()` and `S(sx, sy)`; pin with M2b offscreen Metal & unit regression tests. |
| **R7** | **GPU memory / pass spikes from stacked Multi-Effects & 16 Blend Modes (M2b).** | Medium | Cap `effects.len() <= 16` (max 1 LayerBlur, 1 BackgroundBlur); keep SDF DropShadow & InnerShadow 0-pass analytic (`[V]` Probe 2); share 1 `orig_mask` per node across all raster shadows; retain M1c's `384 MiB` `Effects.pool`, `2048px` step cap, and `OutOfMemory` fallback. |
| **R8** | **Classic Constraints clamp collapse during interactive resize drags (M2b).** | Medium | Evaluate constraints against `draft.gesture_start` baseline dimensions during active drag gestures (D10), never incrementally per frame. |
| **R9** | **SVG Import attack surface & fidelity boundary (M2c).** | High | Hard caps (`<= 8 MiB`, `<= 50k` XML nodes, depth `<= 48`, `MAX_USE_DEPTH = 16`), disable DTD/entity expansion (`roxmltree` default `[V]`), hard-reject scripting/external URLs/`foreignObject` even in `skip_unsupported`, return structured warnings for unsupported CSS filters/styles rather than silent data loss. |
| **R10** | **`nsh` host graph resolution when adding `svgtypes = "=0.16.2"` in M2c `[U]`.** | Low | Both `Cargo.lock` and `ext/kyanbasu-native/Cargo.lock` already verified `+1/-0`, zero third-party `DEPS-CHANGED`, single `wgpu 30.0.2` `[V]`. Re-verify `nsh check && nsh test` in M2c stage 0; zero-crate `roxmltree`-only fallback available immediately. |
| **R11** | **Variable mode switch + Component Variant sync oscillation or override pollution (M2d).** | Medium | Strict acyclic pass order (`Pass 4a -> Pass 5 -> Settle`), variables never mutate `overrides`, exposed properties enforce single-writer rule, `String` variable binding rejected on rich-span text, `Arc::ptr_eq` idempotence tested across Light/Dark + variant swaps. |

---

## 12. USER DECISIONS NEEDED

Each item gives a recommended default. A blocking item must be answered before the named phase starts.

**Answered by the user on 2026-12-24, at the M2 plan gate: every item (`U1`–`U9`) takes its recommended default, and M2a–M2d advance continuously with per-phase headless QA, deferring live macOS GUI verification (`docs/reviews/m2-deferred-live-verify.md`) to a combined post-M2d live verify & fix session.**
- **U1:** (a) Controller-only `SetActivePage` during agent turns + session-only `page_views` (not persisted in `.kyan`).
- **U2:** (a) Tagged JSON (`KYAN/1`, 8 MiB cap) via `nsh` `Clipboard.writeText` + plain-text canvas paste creates an `AutoWidth` `Text` node at viewport center.
- **U3:** (a) Auto-detach cross-document pasted instances into editable `Frame`s; keep live `Instance` when pasting within the same document (or when Main and Instance are copied together).
- **U4:** (a) Preserve M1 U6 node-local shadow offset + visual glyph mirror under `O(2)` flip + persist user-dragged `Page.guides` in v7.
- **U5:** (a) Replace legacy scalar effect fields with canonical `effects: Vec<Effect>` (`<= 16`, stable `id` per effect) + container `PassThrough` default (`Normal` on leaves).
- **U6:** (a) Pin `svgtypes = "=0.16.2"` (`+1/-0` crate, zero third-party `DEPS-CHANGED`, single `wgpu 30.0.2`) alongside already-locked `roxmltree = "=0.21.3"` and `unicode-segmentation = "=1.14.0"`; emit semantic `<text>`/`<tspan>` by default (+ optional `outline_text`); Export Presets support PNG + SVG.
- **U7:** (a) Color Emoji via `swash 0.2.11` (`sbix` + `CBDT` + `COLRv0`, 0 new crates).
- **U8:** (a) All 4 variable types (`Color`, `Number`, `String`, `Boolean`) + `Alias` + Page and Frame/Instance `mode_overrides` + undoable detach-on-delete in use (preserving last resolved values).
- **U9:** (a) Frame-backed `ComponentSet` + 3-tier override transfer (`PropId` -> `slot_id` -> unambiguous `(name, kind)`) with `on_unmapped: "drop"` default + diagnostic warnings (`"reject"` opt-in).
- **U10 (added 2026-12-24):** Migrate `crates/kyanbasu-core/src/layout.rs` from the hand-rolled M1d subset to the already-locked **`taffy = "=0.16.1"` (`default-features = false, features = ["std", "flexbox", "grid"]`)** as the **first node of M2b** (`m2b-taffy-layout-migration`), matching `nsh-core 0.10.1`'s exact feature subset (avoiding `flexbox_balance`, `+0` new packages in both lockfiles — only `kyanbasu-core` adding a dependency edge to locked `taffy 0.16.1`), preserving rotated-child AABB wrapping, Parley `Measure` integration, `Arc::ptr_eq` idempotence, and R12 `<= 0.5 ms` normalize budget.

Later runs treat these as binding and do not ask again. The table below keeps the original options for reference.

| # | Question | Options & Trade-offs | Recommended Default | Blocks |
|---|---|---|---|---|
| **U1** | **Viewer page switching during agent control & per-page camera persistence:** (a) Should switching pages be blocked while an agent controls? (b) Should per-page cameras stay session-only or persist in `.kyan`? | **(a) Controller-only `SetActivePage` during agent turns + session-only `page_views`:** prevents viewer clicks from conflicting with the agent's live `Scene`/`hit_test`/`simulate_input` and keeps `.kyan` git diffs clean (viewers still have `list_pages`/`get_document(page)` and active-page pan/zoom).<br>**(b) Viewer-browseable with split `active_page`/`agent_page`:** lets viewer inspect other pages live during agent turns, at the cost of dual-scene isolation complexity.<br>**(c) Persist per-page cameras in `.kyan`:** restores exact pan/zoom across reopens, but dirties files/git diffs on every pan. | **(a) Controller-only during agent turns + session-only `page_views` (not persisted in `.kyan`).** | **M2a** |
| **U2** | **OS clipboard format for nodes & plain-text canvas paste (`Cmd+V`):** How should copied nodes be placed on the macOS clipboard, and what should `Cmd+V` do with ordinary plain text? | **(a) Tagged JSON via `nsh` `Clipboard.writeText` (`KYAN/1 <json>`, 8 MiB cap, 0 Obj-C code) + plain-text `Cmd+V` creates an `AutoWidth` `Text` node at viewport center** (matches Figma; note pasting into a text editor shows the `KYAN/1` JSON).<br>**(b) Private macOS `NSPasteboard` custom UTI adapter (`dev.kyanbasu.nodes-json`):** hides JSON from external text apps, at the cost of custom Objective-C/AppKit native code and lifecycle tests.<br>**(c) Tagged JSON (`KYAN/1`), but ignore ordinary plain text on canvas.** | **(a) Tagged JSON (`KYAN/1`, 8 MiB cap) + plain-text paste creates an `AutoWidth` `Text` node.** | **M2a** |
| **U3** | **Pasting a copied Component `Instance` into a different `.kyan` document** (where its Main Component does not exist)? | **(a) Auto-detach into an editable `Frame`** preserving full resolved appearance (while keeping live `Instance` when pasting within the same document, or when both Main and Instance are copied together).<br>**(b) Automatically import a hidden copy of the Main Component** into the destination document (mutates document beyond selection).<br>**(c) Reject cross-document paste of instances.** | **(a) Auto-detach cross-document; keep live `Instance` same-document.** | **M2a** |
| **U4** | **Shadow offset direction under `flip_x`/`flip_y` & `rotation`, and persistent user-dragged ruler guides:** | **(a) Preserve M1 U6 node-local shadow offsets + visual glyph mirror under `O(2)` flip, AND persist user-dragged `Page.guides` in v7** (zero visual change to M1 rotated fixtures; immediate ruler-guide utility).<br>**(b) Switch v7 Drop/Inner Shadow `(x, y)` to world/screen light-source space** (so flipping an icon keeps page lighting consistent, at the cost of changing M1 U6 rotated-shadow appearance).<br>**(c) Defer persistent `Page.guides` to post-M2** (ship canvas rulers + smart guides + Frame layout grids only). | **(a) Preserve M1 U6 local shadow offset + visual glyph mirror + persist `Page.guides` in v7.** | **M2b** |
| **U5** | **Schema v7 `effects` unification & container default `BlendMode`:** | **(a) Replace M1 `shadow`/`layer_blur`/`background_blur` with canonical `effects: Vec<Effect>` (`<= 16`, stable `id` per effect, `v6_to_v7` migration) + `PassThrough` default on containers (`Normal` on leaves):** single source of truth for Inspector, overrides, SVG, and Variables; Figma-accurate container blending preserving 1× fast path.<br>**(b) Keep legacy scalar fields alongside `effects` + isolate containers as `Normal` by default** (dual-truth risk; breaks child blend modes against canvas backdrop). | **(a) Canonical `effects: Vec<Effect>` + container `PassThrough` default (`Normal` on leaves).** | **M2b** |
| **U6** | **SVG Import crate strategy, SVG text policy, & Export Preset formats:** | **(a) Pin `svgtypes = "=0.16.2"` (`+1` crate in both lockfiles, `removed=0`, 0 third-party `DEPS-CHANGED`, single `wgpu 30.0.2` `[V]`) alongside already-locked `roxmltree = "=0.21.3"` & `unicode-segmentation = "=1.14.0"`; emit semantic `<text>`/`<tspan>` by default (+ optional `outline_text: bool`); Export Presets support PNG + SVG (`+0` encoder crates).**<br>**(b) Strict `+0` added crates across all of M2 (`roxmltree`-only + custom ~500-line CSS color/transform/length parser).**<br>**(c) Also add JPEG to Export Presets** (requires adding a JPEG encoder crate). | **(a) `roxmltree` + `unicode-segmentation` + `svgtypes = "=0.16.2"` (`+1` crate); `<text>`/`<tspan>` default + `outline_text` option; PNG + SVG presets.** *(Choose `(b)` if strict `+0` added crates across all of M2 is preferred.)* | **M2c** |
| **U7** | **Color Emoji format coverage:** | **(a) `swash 0.2.11` (`sbix` Apple Color Emoji + `CBDT` + `COLRv0`, 0 new crates, verified on macOS Metal `[V]`).**<br>**(b) Also implement a custom `skrifa` `ColorPainter` for `COLRv1` gradient vector emoji fonts** (significant extra rendering scope for non-macOS fonts). | **(a) `swash 0.2.11` (`sbix` + `CBDT` + `COLRv0`).** | **M2c** |
| **U8** | **Design Tokens / Variables scope & delete-in-use policy:** | **(a) All 4 types (`Color`, `Number`, `String`, `Boolean`) + `Alias`, supporting both Page and Frame/Instance `mode_overrides` inheritance, and detaching bindings (preserving last resolved values, undoable) when deleting a variable in use** (Figma UX).<br>**(b) Document-wide active mode per collection only + strict reject-on-delete in use** (simpler, like M1 U7 component delete guard, but cannot preview Light + Dark frames side-by-side on one page). | **(a) All 4 types + Page & Frame/Instance `mode_overrides` + detach-on-delete (undoable).** | **M2d** |
| **U9** | **Component Sets / Variants container model & unmapped override handling on variant swap:** | **(a) Frame-backed `ComponentSet` (0 new `NodeKind`, Auto Layout container) + 3-tier override transfer (`PropId` -> explicit `slot_id` -> unambiguous `(name, kind)` fallback) with `on_unmapped: "drop"` default + diagnostic warnings** (Figma UX).<br>**(b) Strict explicit `slot_id` only with `on_unmapped: "reject"` default** (never drops overrides silently, but requires manual slot tagging on every variant). | **(a) Frame-backed `ComponentSet` + 3-tier transfer (`on_unmapped: "drop"` default + warnings, `"reject"` opt-in).** | **M2d** |

---

## 13. Unverified Items Carried Forward

1. **Physical macOS Finder drag-drop & live `Clipboard.readImage()` / `readFiles()` on the integrated Rust `<Canvas>`:** Headless JS `gpuView` routing (`[V]` Astra) and `nsh-platform-macos 0.10.1` source (`[V]` Carbon) are verified; real Finder drop coordinates (under sidebars, Retina scale, and zoom), Finder `Cmd+C` TIFF icon avoidance, and live `Menu.popup` screen clamping must be verified in `M2a-7`.
2. **Focus-reactive `Edit` menu responder timing on live macOS AppKit:** Verified in `chrome.rs:2131-2158` `[V]`; real `<Input>` -> `<Canvas>` focus transitions with `Cmd+C/X/V` must be verified live in `M2a-7`.
3. **Full `Session::dispatch` 10k timing after R12 `DocIndex` (`[V]` verified in M2a):** Measured in `--release` on Apple M4 Max over 51 samples (`19c70cd`): `components_10k` `normalize` median `55.083 µs` (`48.292 µs` at `6485c84`), `Scene::build` median `1.70025 ms`, full `Session::dispatch` median `4.279125 ms`, and `rebuild_10k` median `1.186458 ms`. Re-verify `<= 0.5 ms` normalize in M2d after Pass 5 write-through lands.
4. **Independent CPU numeric verification of all 16 W3C Blend Modes & BGRA/RGBA channel orders (`[V]` verified headlessly in M2b):** `offscreen::tests::effects::stack::w3c_premultiplied_formats_and_scales` (`5a9932d`) verified all 16 W3C compositing modes across 16 `(ab, a)` alpha pairs in both `Rgba8Unorm` and `Bgra8Unorm` at `1×` and `2×` scales on Apple M4 Max Metal against an independent `f64` CPU reference (`<= 1` LSB, `0` `rgb > a` violations, plus `PassThrough` vs `Normal` container isolation); live AppKit/Metal visual inspection remains tracked in `docs/reviews/m2-deferred-live-verify.md`.
5. **COLRv0/COLRv1 positive fixture & RTL/wrapped rich-text IME:** `swash 0.2.11` `sbix` Apple Color Emoji and Latin/emoji Parley spans are verified `[V]`; the atlas unit test covers synthetic translucent COLRv0 and bitmap pixels. Positive COLRv0 font rendering, bidirectional/wrapped rich-text selection and live Chinese/Japanese IME checks are deferred to the combined post-M2d session.
6. **`nsh` host graph resolution with `svgtypes = "=0.16.2"` (if chosen in U6):** Verified against both root and native `Cargo.lock` `[V]`; `nsh check && nsh test` host build verification runs in M2c stage 0.
7. **Figma conventions cited as behavioral precedent:** `Cmd`-bypass snapping/constraints, global undo page reveal, plain-text paste creating `AutoWidth` text, auto-unbinding on direct edit, and name-matched variant override fallback remain `[U]` product choices governed by §12.

---

## 14. M2a As-Built Status, Deviations & M2b Baseline

### 14.1 Recorded M2a Deviations and Non-Blocking Notes (`93e6c94..19c70cd`)
1. **Tree depth cap kept at `MAX_DEPTH = 48` (`crates/kyanbasu-core/src/document.rs:5`) rather than `64` (§4.2):** Preserves M1's existing depth limit (`<= 48`, matching `MAX_COMPONENT_DEPTH` and `clipboard.rs`) so nested v6 page JSON stays inside `serde_json`'s recursion limit on open and save.
2. **Reflowing trees containing mains bypass leaf-only sync (`RootFlags.has_component`, `1114ac8`):** `DocIndex` tracks `has_component` per root subtree (`crates/kyanbasu-core/src/document_index.rs:36-42`) so layout reflows that resize a main frame (such as an Auto Layout sibling resizing a `Fill` main) fall back to full topological `sync_instances` rather than `sync_leaves`.
3. **Nested-instance clipboard promotion and partial cross-doc paste semantics (`1114ac8`, `6485c84`, `19c70cd`):**
   - Copying a materialized nested `Instance` without its outer owning `Instance` (`Session::copy_nodes` -> `promote_nested_instance` in `crates/kyanbasu-core/src/clipboard.rs:40-105`, `19c70cd`) re-roots descendant `source` IDs by `k` hops into the copied instance's component subtree and merges enclosing outer-instance override masks onto the copied instance so pasted copies keep all overrides and stay live.
   - When an outer main and its instance are pasted without an inner nested main (`6485c84`), the inner instance detaches to a `Frame` (counted in `DispatchOk.detached_count`) while keeping remapped `source` links on that frame and its descendants so outer-main edits still propagate. When an outer instance itself detaches, all nested instances beneath it freeze (`source = None`). Paired root `Rotation` overrides are recorded in a second pass after all pasted mains are inserted (`1114ac8`).
4. **Finder file paste termination and multi-file `Cmd+V` vs `Paste Here` (`src/store/editor.ts:346-356`):** Any non-empty `Clipboard.readFiles()` list terminates `pasteCanvas` before `readImage()` or `readText()` (`1114ac8`), preventing unsupported Finder copies (PDFs, folders) from pasting `public.tiff` icons or filenames. `Paste Here` (`at` supplied) and Finder drag-drop batch multiple files via `Kyanbasu.dropImages` (`+24/+24` stagger, single undo entry, symlink/corrupt skip), whereas `Cmd+V` without `at` loops sequential `Kyanbasu.importImage(path)` calls at `(0, 0)` (non-blocking polish note).
5. **Minor UI menu notes (non-blocking):** Right-click context `Copy` (`src/store/context_menu.ts:23`) and `copyCanvas(false)` remain enabled for viewers during agent control, whereas `Edit -> Copy` (`src/store/menu.ts:71`) shares `!canEdit()` gating with `Cut`/`Paste`/`Duplicate`; `context_menu.ts` retains `pending` in closure until the promoted `set_selection` publishes.

### 14.2 What M2b Starts From
- **Schema & fixture prerequisite:** `CURRENT_VERSION = 6` (`crates/kyanbasu-core/src/file.rs:14`) with five committed fixtures (`m0-v1.kyan`..`m1d-v5.kyan`). **M2b stage 0 must freeze `crates/kyanbasu-core/tests/fixtures/m2a-v6.kyan` on the untouched v6 writer first** (multi-page document with non-default page `background`, cross-page main + overridden instance, embedded PNG/JPEG `Paint::Image`, `layer_blur`, `background_blur`, `shadow`, Auto Layout, `Path`, `Group`, and `retired` IDs) before introducing `v6_to_v7` (`CURRENT_VERSION = 7`).
- **Page, index, and scene seams in place:**
  - `Page { id, name, roots, background }` (`crates/kyanbasu-core/src/model.rs`) is `Arc`-wrapped in `Document.pages: Vec<Arc<Page>>` and snapshotted in `history::Entry.pages` (`history.rs:20`), ready for `Page.guides: Vec<RulerGuide>` (§6.3, §12 U4).
  - `DocIndex` (`crates/kyanbasu-core/src/document_index.rs`) maintains `source_to_copies`, `component_to_instances`, `node_to_page`, and `RootFlags` with `invalidate_index()` wired across structural commands, `PasteNodes`, `Open`, and `Undo`/`Redo`.
  - `Session::scene` (`crates/kyanbasu-core/src/session.rs:461`) caches on `(Arc::as_ptr(&doc), active_page)` and builds off-page snapshots via `Session::page_snapshot`.
  - `Command::changes_view()` (`crates/kyanbasu-core/src/command.rs:351`) is the exact viewer-allowed gate hook for M2b's `SetViewOptions` (`SetActivePage` stays in `editor_only()` outside `changes_view()`).
- **`SE(2) -> O(2)` call sites to upgrade together in M2b stage 0 (§6.1, R6):** `Affine::rotation_deg()` (`crates/kyanbasu-core/src/geometry.rs:94`), `MoveNodes` / `UngroupNodes` / `RotateNodes` (`document.rs`), `Session::copy_nodes` & `Prepared::insert` root transforms (`clipboard.rs:124-130, 344-354`), `rotated_resize_patch` (`tools.rs`), multi-selection box orientation (`snapshot.rs`), and resize handle cursors (`ext/kyanbasu-native/src/canvas.rs`) currently assume `det = +1` and must route through `Affine::decompose_o2()` and `flip_x` / `flip_y`.
- **Render & lockfile baseline:** `Effects::area` and `Op::Backdrop` (`crates/kyanbasu-render/src/scene/effects.rs`) already crop allocations to visible parent bounds + filter support and clamp scissors, ready for M2b stacked `effects: Vec<Effect>`, hybrid `InnerShadow`, W3C 16 `BlendMode` backdrop copies, and 1× GPU overlays (Frame Layout Grids, Smart Guides, 20pt Rulers). Both `Cargo.lock` (`421` packages) and `ext/kyanbasu-native/Cargo.lock` (`396` packages) start byte-identical to `7afe402` and stay `+0/-0` across M2b (§4.6).

---

## 15. M2b As-Built Status, Deviations & M2c Baseline

### 15.1 Recorded M2b Deviations and Non-Blocking Notes (`a7e8750..5a9932d`)
1. **Unrounded `f32` Taffy layout solver over `f64` node geometry (`c13594e`, `crates/kyanbasu-core/src/layout.rs`):** `taffy 0.16.1` evaluates Flexbox per container in unrounded `f32` while `Document` retains `f64` coordinates with `1e-9` write guards (`resize`, `frame`) for `Arc::ptr_eq` idempotence. Non-wrap cross-axis `Fill` sizes explicitly through `bound(n, b, cross_space)` rather than CSS `stretch` so max-constrained items still follow `counter_align`.
2. **Stroke-aware raster shadow masks and translucent inner-shadow leaf isolation (`0c2b146`, `crates/kyanbasu-render/src/stream.rs:268-281, 381-416`):** Raster `Op::Mask` allocates over `DisplayItem::stroke_bounds()` so `Path` and outside-stroked `Paint::Image` nodes cast full stroke-inclusive drop shadows, replaces the shared mask with fill-only coverage before `Op::InnerShadow` when both fill and stroke are present, promotes stroke-only silhouettes when `fill_end == pending` so stroke-only paths receive inner shadows, and isolates leaves with `opacity < 1.0` and visible `InnerShadow` in `Op::Push` so node opacity attenuates once.
3. **Top-down synced constraint projection and open-gesture instance baseline fallback (`3b29d23`, `5a9932d`, `crates/kyanbasu-core/src/{components,constraints}.rs`, `src/panels/Inspector.tsx:246`):** Both full `sync_instances` and fast-path `sync_leaves` project inherited child constraints parent-first from each source parent's size to the resized copy's size (scaling inherited `Path` curves from source dimensions) without recording overrides; `Inspector.tsx` exposes `Constraints` for direct children of both `Frame` and `Instance` parents (`5a9932d`); and `Document::constraint_bypass` falls back to `self.nodes[&owner]` when resizing an `Instance` created mid-gesture (`5a9932d`).
4. **Ruler-guide snapping gated on visible rulers and active geometry snapping (`7555e58`, `5a9932d`, `crates/kyanbasu-core/src/snap.rs:14-24, 207-211`):** `ViewOptions` defaults to `show_rulers: false` (with `snapping`, `smart_guides`, `snap_grids`, and `show_layout_grids` defaulting to `true`). Matching `layout_grids` (`show_layout_grids && snap_grids`), persistent `Page.guides` enter `SnapDrag` and `query_snap` only when `show_rulers && snapping` (`5a9932d`) so hidden guides never snap invisibly.
5. **Dedicated `256×256` UI digit atlas (`7555e58`, `crates/kyanbasu-render/src/stream/guides.rs:9-33`):** Ruler tick coordinates and Smart Guide distance pills rasterize `"0123456789.-"` into an isolated `Labels` `Atlas` so panning and zoom tick updates never evict cached scene glyph masks.
6. **Non-blocking polish notes:** `NodeInit` and `UpdateNode` accept `layout_grids` on both `Frame` and `Instance`, whereas `Command::SetLayoutGrids` (`document.rs:933`) and `Inspector.tsx` `LayoutGrids` currently scope dedicated grid editing to `Frame`; multi-selection handle snapping uses `Affine::IDENTITY` handles (`snap.rs:219`); `hover_at` does not mask hover hits under the 20 pt ruler strips before pointer press (`tools.rs:402`); `fit_groups` re-fits `Group` bounds after child constraint projection on settle; and `Inspector.tsx` `changeEffects` reads the `nodes()` signal snapshot on click.

### 15.2 What M2c Starts From
- **Schema & fixture prerequisite:** `CURRENT_VERSION = 7` (`crates/kyanbasu-core/src/file.rs:14`) with six committed fixtures (`m0-v1.kyan`..`m2a-v6.kyan`). **M2c stage 0 must freeze `crates/kyanbasu-core/tests/fixtures/m2b-v7.kyan` on the untouched v7 writer first** (covering multi-effects `drop_shadow` + `inner_shadow` + `layer_blur` + `background_blur` with stable IDs, W3C `blend_mode` + container `pass_through`, `flip_x`/`flip_y` `O(2)` nodes, Classic Constraints on `Frame` and `Instance` children, `Page.guides`, and `Frame.layout_grids`) before bumping `CURRENT_VERSION = 8` (`v7_to_v8`).
- **Lockfile & dependency baseline (§4.6, §12 U6):** Root `Cargo.lock` (`421` packages) and `ext/kyanbasu-native/Cargo.lock` (`396` packages) start at `c13594e` (`taffy = "=0.16.1"` wired into `kyanbasu-core`, single `wgpu 30.0.2`). In M2c stage 0, `roxmltree = "=0.21.3"` and `unicode-segmentation = "=1.14.0"` are already locked (`+0`), while `svgtypes = "=0.16.2"` adds `+1 / -0` package with zero third-party `DEPS-CHANGED` (audit both lockfiles with `lockdiff.py` and re-verify `nsh check && nsh test`, then freeze both lockfiles for the remainder of M2c and M2d).
- **Rich Text & Color Emoji seams (§7.1–7.2):**
  - `TextService` (`crates/kyanbasu-core/src/text.rs`) and inline editing (`crates/kyanbasu-core/src/inline.rs`, `App.tsx` `<InlineSink>`, `src/store/inline.ts`) currently lay out single-style `NodeKind::Text` over Unicode scalar offsets; M2c adds `spans: Vec<TextSpan>` + `italic`/`underline`/`strikethrough`, `unicode-segmentation` extended grapheme cluster checks on `format_text` and cursor motion, `y = gr.baseline() - offset` decoration bars, and `OverrideField` coverage.
  - Both the scene `Atlas` (`crates/kyanbasu-render/src/atlas.rs`) and the UI `Labels` `Atlas` (`crates/kyanbasu-render/src/stream/guides.rs:9-33`) share `@group(1)` (`scene.rs`, `scene.wgsl`, `Batch` in `stream.rs:103-109`). Extending `@group(1)` with `@binding(2) colorAtlas` (`Rgba8Unorm`, lazy `1024²` pages + permanent `1×1` placeholder) must keep both scene and UI `ui` draw passes bound cleanly while preserving `sizeof(Instance) == 112 B`.
- **SVG Export/Import & Export Presets seams (§7.3):**
  - All M2b visual properties — `NodeInit::orientation()` `O(2)` transforms, `effects: Vec<Effect>` with stable IDs, W3C `blend_mode` + `PassThrough`, analytic `Clip` chains, `Paint::Image` base64 `ImageStore`, and stroke-aware `visual_bounds` — are in place for `export_svg`, editable `import_svg` (wired into `Insert -> SVG…`, Finder `.svg` drop alongside `dropImages`, and `pasteCanvas` `<svg` detection ahead of `Clipboard.readFiles()`), and `NodeInit.export_presets` / `export_batch`.
  - `kyanbasu-agent` currently exposes **19 MCP tools** (`crates/kyanbasu-agent/src/tools.rs`, `tests/e2e.rs`), with `AgentKind::Acp` `user_only` filesystem guards ready to extend to `import_svg { path }`, `export_svg { path }`, and `export_batch`.
