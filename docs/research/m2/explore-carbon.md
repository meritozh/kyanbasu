# Kyanbasu M2 Architecture Proposal — Architect #3 (`carbon`)

Date: 2026-12-24 · Baseline: `kyanbasu` `main` at `93e6c94` (`[V]`), `../acp-universe` at `06f8428` (`[V]`).
Lenses: `explore` + `options` + `first-principles`.
Scratch probes & logs: `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/carbon/` (`[V]`).

**Evidence Labels:**
- **`[V]`** — Verified directly by reading cited repository/crate source `file:line` or executing an isolated probe in `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/carbon/`.
- **`[U]`** — Unverified design target, external Figma product convention, or live AppKit runtime behavior not yet executed in the full app window.

---

## 1. First-Principles Audit & Binding Invariants

### 1.1 Binding Invariants Carried Forward (`[V docs/m1-architecture.md:58-77]`)
1. **Single mutation funnel & `Arc<Node>` undo:** Every document and editor state mutation flows through `Session::dispatch` (`crates/kyanbasu-core/src/session.rs:485` `[V]`). History entries remain `O(changed)` `Arc` pointer swaps (`crates/kyanbasu-core/src/history.rs:15-24` `[V]`), never cloning unchanged subtrees or image byte buffers.
2. **Exclusive control:** Both core `Session::check_gate` (`session.rs:692` `[V]`) and TSX `canEdit()` (`src/store/editor.ts:88` `[V]`) gate every mutating command, menu item, context-menu action, clipboard paste, drag-drop, and Inspector control. Panel agents (`AgentKind::Acp`) remain blocked from host filesystem reads/writes (`ErrorKind::UserOnly`, `tools.rs:161-170, 321, 395` `[V]`).
3. **Lock-free immutable rendering:** `CanvasRenderer` and `Offscreen` read immutable `Arc<RenderSnapshot>` published via `ArcSwap` (`session.rs:55, 360` `[V]`), holding zero locks across `SceneRenderer::draw` (`crates/kyanbasu-render/src/scene.rs:290` `[V]`).
4. **Backward-compatible `.kyan` migrations:** All historical fixtures (`m0-v1.kyan`..`m1c-v4.kyan` plus `m1d-v5.kyan` captured before M2a schema work) open via pure `serde_json::Value` step-by-step migration (`crates/kyanbasu-core/src/file.rs:62-75` `[V]`).
5. **Frozen dependency graph:** No upgrade/downgrade of `nsh` (`0.10.1`), `wgpu` (single `30.0.2`), Rust (`1.100.1`), `apple-ship`, or any locked crate (`Cargo.lock` 421 entries, `ext/kyanbasu-native/Cargo.lock` 396 entries `[V]`).
6. **Full-stack completeness:** Every M2 feature ships with UI entry point, MCP/CLI entry point (`dispatch` or justified dedicated tool), undo/redo, `docs/agent-api.md` coverage, and automated tests.

### 1.2 Challenging Inherited M1 Assumptions (`first-principles`)

| Inherited M1 Assumption | Why It Breaks or Bloats M2 | Clean First-Principles Redesign |
|---|---|---|
| **A1.** "`Document` has one `roots: Vec<NodeId>`, so Multi-Page needs per-page `Document`s or a new `NodeKind::Page`." | Per-page `NodeStore`s break cross-page `Instance -> Main` lookups and `retired` ID uniqueness. Conversely, making `Page` a `NodeKind` breaks every `parent.is_none()` check (`tools.rs:508` frame-body marquee `[V]`, `tools.rs:747` flow drag-out `[V]`, `document.rs:611` root align guard `[V]`). | Keep **one shared flat `Document.nodes: HashMap<NodeId, Arc<Node>>`** + `Document.pages: Vec<Arc<Page>>` (`Page { id, name, roots, background }`), `Node.page: PageId` (`O(1)` page ownership), and `EditorState.active_page: PageId`. Roots keep `parent: None`; `Scene::build` walks only `active_page.roots`. |
| **A2.** "Effects are fixed optional fields (`shadow`, `layer_blur`, `background_blur`) on `NodeInit`." | Keeping legacy scalar fields alongside `effects: Vec<Effect>` creates dual-truth bugs across validation, `OverrideField`, Inspector, SVG export, and `Stream::build`. | Fold `background_blur`, `shadow`, and `layer_blur` into `NodeInit.effects: Vec<Effect>` in `v5_to_v6` / `v6_to_v7` JSON migration (rewriting `Instance.overrides` `"shadow" \| "layer_blur" \| "background_blur"` -> `"effects"`), deleting the three legacy fields in Rust. |
| **A3.** "World transforms are rigid `SE(2)` (`det = +1`), so `b.atan2(a)` recovers `rotation`." | Adding `flip_x`/`flip_y` extends transforms from `SO(2)` to orthogonal `O(2)` (`det = ±1`). When `det = -1` (`R(θ)·S(-1, 1)`), `a = -cos θ, b = -sin θ`, so `Affine::rotation_deg()` (`geometry.rs:94` `[V]`) returns `θ + 180°` and `tools.rs:913` (`rotated_resize_patch` `[V]`) jumps by `width`! | Standardize on canonical `O(2)` decomposition `R(θ) · S(sx, sy)` via `Affine::decompose_o2() -> (f64, bool)` (`det < 0 => ((-b).atan2(-a), true)`), routing reparent, ungroup, rotate, resize, and cursor angles through it. |
| **A4.** "`@group(1)` binds only 1 texture (`@binding(0)`), so color emoji must switch bind groups per emoji." | Inline emoji text like `"Hi 🎨 Bold 🚀!"` would split into 5+ draw batches (`R8 -> RGBA8 -> R8 -> RGBA8 -> R8`). And `Instance` (`112 B`, `stream.rs:49-66` `[V]`) already has 12 bytes of unused padding (`_pad: [u32; 3]`). | Add `@binding(2) var colorAtlas: texture_2d<f32>` (`Rgba8Unorm`) to `@group(1)` and reuse `_pad[0..2]` for analytic inner-shadow local offset `[f32; 2]`. `sizeof(Instance)` stays `112 B` and mixed SDF + monochrome text + color emoji + underline/strikethrough draw in **1 batch** (`[V]` Probe 3). |
| **A5.** "SVG Import and Desktop Clipboard/Drop require new heavy crates (`usvg`, `arboard`)." | `usvg` pulls ~15+ crates and flattens `Rectangle` radii and `Text` into uneditable paths; external clipboard crates risk `objc2` version conflicts. | **Zero new external crates across all 8 M2 pillars (`added=0, removed=0` `[V]`):** `roxmltree 0.21.3` and `kurbo 0.13.2` are *already locked* in both `Cargo.lock` files `[V]`, and `nsh 0.10.1` *already ships* `Clipboard`, `onFileDrop`, `onContextMenu`, and `Menu.popup` `[V]`. |
| **A6.** "`Document::normalize` scans all `doc.nodes` and clones 9,900 subtree `Arc`s on every component edit." | Causes R12 `components_10k` normalize median `2.612 ms` (`m1d/review.md:57` `[V]`), above the `0.5 ms` target. | Record mutated IDs directly in `Document::edit` (`O(1)`), maintain/index `source -> SmallVec<[NodeId; 4]>` for incremental leaf propagation, and skip pre-settle `subtree(top)` `Arc` capture when `top` contains no Auto Layout or `Group`. |

---

## 2. Summary of Executed Real Probes (`[V]`)

All probes were compiled `--offline` against the workspace's exact locked crate versions and executed on **Apple M4 Max (Metal, `wgpu 30.0.2`, `rustc 1.100.1`)** under `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/carbon/` (logs: [probes.log](file:///Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/carbon/probes.log), [lockdiff.log](file:///Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/carbon/lockdiff.log), rendered artifact: [probe3-richtext-emoji.png](file:///Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/carbon/probe3-richtext-emoji.png)):

1. **Crate Resolution & `lockdiff.py` Probe ([run_lockdiff_probe.sh](file:///Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/carbon/run_lockdiff_probe.sh), [lockdiff.log](file:///Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/carbon/lockdiff.log)) `[V]`:**
   - Adding `roxmltree = "=0.21.3"` to `crates/kyanbasu-core/Cargo.toml` resolved offline against both workspace lockfiles:
     - Root `Cargo.lock`: `old=421 new=421 added=0 removed=0`, `DEPS-CHANGED kyanbasu-core 0.1.0 ['roxmltree']`, `wgpu versions: ['30.0.2']`.
     - `ext/kyanbasu-native/Cargo.lock`: `old=396 new=396 added=0 removed=0`, `DEPS-CHANGED kyanbasu-core 0.1.0 ['roxmltree']`, `wgpu versions: ['30.0.2']`.
   - **Result:** All 8 M2 pillars require **zero new crates** (`added=0, removed=0`).
2. **Negative-Determinant (`flip_x`/`flip_y`, `det = -1`) Metal & Geometry Probe ([main.rs:64-298](file:///Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/carbon/gpu_probes/src/main.rs#L64-L298)) `[V]`:**
   - Verified SDF `roundedBox` with asymmetric radii `[16, 0, 0, 0]` under `xform = [-1, 0, 0, 1, 50, 10]` (`det = -1`): local `tl=16` corner moved cleanly to world top-right `(49, 11) -> [0,0,0,0]`, world top-left `(11, 11) -> [10,0,245,255]`, and local red-to-blue gradient reversed to blue-left / red-right (`[16,0,239,255]` vs `[245,0,10,255]`).
   - Verified `lyon_tessellation 1.0.23` triangle mesh under `det = -1` with `PrimitiveState::default()` (`cull_mode: None`, `scene.rs:105` `[V]`): **not culled** (`[0, 255, 0, 255]`), and clipped cleanly by an inverted `det = -1` analytic `ClipGpu` rounded corner (`(109, 11) -> [0, 0, 0, 0]`).
   - Verified `linesweeper 0.5.0` `BinaryOp::Intersection` on a `det = -1` flipped `BezPath` under `FillRule::NonZero`: winding `-1 != 0` preserved exact intersection `Rect { x0: 28.0, y0: 0.0, x1: 40.0, y1: 20.0 }`.
3. **Analytic Inner Shadow & W3C 16 Blend Modes Metal Probe ([main.rs:303-529](file:///Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/carbon/gpu_probes/src/main.rs#L303-L529)) `[V]`:**
   - Verified all **16 W3C Blend Modes** (`Normal`..`Luminosity`, including piecewise W3C `SoftLight` `D(cb)` and non-separable `setLum`/`setSat`/`clipColor`) across 64 `(ab, as)` alpha combinations (`1,024` texels): **zero premultiplied-alpha violations (`r <= a && g <= a && b <= a`)** and exact identity `composite(mode, transparent, src) == src` when `ab == 0`.
   - Verified 0-extra-pass **Analytic Inner Shadow** (`1.0 - boxShadow(p - offset, h - spread, r - spread, sigma)` clipped by `coverage`) against a 4×4-supersampled 2D separable Gaussian convolution reference across `2,048` interior pixels: **`max_abs_diff = 0.809 / 255` (< 1 LSB), `mean_abs_diff = 0.147 / 255`**.
4. **Parley 0.14 Rich Text Spans + Swash 0.2.11 Color Emoji + Dual-Slot Single-Batch Metal Probe ([main.rs:534-846](file:///Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/carbon/gpu_probes/src/main.rs#L534-L846)) `[V]`:**
   - Shaped `"Hi 🎨 Bold 🚀!"` in `parley 0.14.0` with per-range `Brush`, `Underline(true)`, `FontWeight::BOLD`, `FontStyle::Italic`, and `Strikethrough(true)`; verified `Cursor`/`Selection` geometry over `🎨` (`1` bounding box).
   - Verified `swash 0.2.11` `Render::new(&[Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit), Source::Outline])` extracts macOS `Apple Color Emoji.ttc` (`sbix`) as `Content::Color`, **and proved `swash` returns straight (unpremultiplied) RGBA8** (`381` pixels had `rgb > a`, confirming mandatory `(c * a + 127) / 255` premultiplication on upload; also confirmed in `swash-0.2.11/src/scale/bitmap/mod.rs:340-345` `[V]`).
   - **Critical sign discovery `[V]`:** `parley_engine::FontMetrics` uses y-up font coordinates for decoration offsets (`fm.underline_offset = -1.82`, `fm.strikethrough_offset = +6.00` at `24pt`), so y-down placement MUST be **`y = gr.baseline() - offset`**, never `+ offset`.
   - Rendered all 11 instances (7 `R8Unorm` glyphs + 2 `Rgba8Unorm` color emojis + 2 decoration bars) in **1 single `rp.draw(0..6, 0..11)` call** via dual-slot `@group(1)` ([probe3-richtext-emoji.png](file:///Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/carbon/probe3-richtext-emoji.png)).
5. **`nsh 0.10.1` Clipboard, File-Drop & Context-Menu Source Audit `[V]`:**
   - Verified `Clipboard` (`writeText`, `readText`, `readFiles`, `readImage`, `writeImage` in `.nsh/types/nsh/index.d.ts:367-387` `[V]`), `onFileDragEnter`/`onFileDragLeave`/`onFileDrop` (`.nsh/types/nsh/types.d.ts:188, 1075-1079` `[V]`), and `onContextMenu` + `Menu.popup(items, e.pagePosition)` (`.nsh/types/nsh/desktop.d.ts:270` `[V]`), plus headless `nsh test` drivers `app.rightClick`, `app.chooseMenuItem`, `app.dropFiles` (`.nsh/types/nsh/test.d.ts:585-597` `[V]`).
   - **Critical macOS pasteboard trap discovered `[V]`:** In `nsh-platform-macos-0.10.1/src/system.rs:1701-1718` vs `1765-1784`, copying an image file in Finder places *both* `public.file-url` and the Finder file icon (`public.tiff`) on `NSPasteboard`. Calling `Clipboard.readImage()` before `Clipboard.readFiles()` pastes the Finder icon instead of the image file! Paste MUST check `readText` (Kyanbasu JSON) -> `readFiles` -> `readImage`.
   - **Critical macOS menu responder trap discovered `[V]`:** In `nsh-platform-macos-0.10.1/src/chrome.rs:2131-2158`, `{ role: "copy" }` sends `sel!(copy:)` up the responder chain (which `<Canvas>` does not answer, dimming `Edit -> Copy`), whereas a static `{ label: "Copy", shortcut: "cmd+c", onSelect }` intercepts `performKeyEquivalent:` *before* focused `<Input>` text fields (`when: "notEditing"` is GPUI-only, `desktop.d.ts:189` `[V]`). Solution: reactive `Edit` menu switching between `{ role }` (when any text `<Input>`/`InlineSink` is focused) and custom canvas handlers (otherwise).

---

## 3. Focus Area #1: Negative-Determinant Transform (`flip_x` / `flip_y`) Analysis

### 3.1 Transform Algebra & Representation Options (`options`)
- **Option A (Store arbitrary 2×2 matrix `[a, b, c, d]` on `NodeInit`):** Supports shear/non-uniform scale, *but* breaks SDF isotropic distances (`roundedBox`, `stroke` width, `boxShadow` `sigma`), invalidates `(width, height)` as true point dimensions, and complicates Inspector fields.
- **Option B (`local(n) = T(cx, cy) · S(sx, sy) · R(θ) · T(-w/2, -h/2)` — flip after rotate):** At `θ != 0`, toggling `flip_x` reflects across the *parent's* axes, meaning a rotated child's local axes shear relative to `rotation` Inspector expectations when `rotation` is edited afterwards.
- **Option C (Recommended — `local(n) = T(cx, cy) · R(θ) · S(sx, sy) · T(-w/2, -h/2)`):**
  - `NodeInit` gains `#[serde(default, skip_serializing_if = "is_false")] pub flip_x: bool` and `pub flip_y: bool` (`NodePatch` gains `flip_x: Option<bool>`, `flip_y: Option<bool>`).
  - Every `local(n)` and `world(n)` lies in the orthogonal group `O(2) ⋉ ℝ²` (`det = ±1`), **preserving exact isotropic Euclidean distances** for SDF corner radii, stroke widths, blur sigmas, and font sizes!
  - Note `R(θ) · S(-1, -1) = R(θ + 180°)` (`det = +1`) and `R(θ) · S(1, -1) = R(θ + 180°) · S(-1, 1)` (`det = -1`). Thus any `O(2)` linear matrix `[a, b, c, d]` decomposes uniquely into canonical `(θ_deg, reflect_x)` (`R(θ) · S(if reflect_x { -1 } else { 1 }, 1)`):
    ```rust
    pub fn scale(sx: f64, sy: f64) -> Self {
        Self { a: sx, b: 0., c: 0., d: sy, e: 0., f: 0. }
    }
    pub fn det(self) -> f64 { self.a * self.d - self.b * self.c }
    /// Decompose an O(2) transform into (rotation_deg, flip_x) where linear = R(rot) * S(flip_x ? -1 : 1, 1).
    pub fn decompose_o2(self) -> (f64, bool) {
        if self.det() < 0. {
            ((-self.b).atan2(-self.a).to_degrees(), true)
        } else {
            (self.b.atan2(self.a).to_degrees(), false)
        }
    }
    ```
  - **Screen-axis Flip Command (`Command::FlipNodes { ids: Vec<NodeId>, axis: FlipAxis }` / `Shift+H`, `Shift+V`):** Mirrors each target's world center across the selection's world AABB center, left-multiplies the node's world linear transform by `M_x = S(-1, 1)` (Horizontal) or `M_y = S(1, -1)` (Vertical), maps back via `parent_world.inverse()`, and writes `(rotation, flip_x, flip_y: false)` via `decompose_o2()` (or toggles `flip_x`/`flip_y` directly when `rotation == 0` so Inspector `flip_y` badge reflects vertical flips cleanly!).

### 3.2 Subsystem-by-Subsystem Impact of `det < 0` (`[V]`)

| Subsystem | Exact Behavior Under `det < 0` | Action Needed |
|---|---|---|
| **SDF Shapes (`scene.wgsl:63-104, 266-304`)** | `vs` keeps `v.local` in node-local `[-h, h]` while `world = affine * lp + translation` mirrors vertex positions `[V Probe 1]`. `fwidth(d)` uses `\|ddx\| + \|ddy\| >= 0`. Asymmetric `corner_radius` `[tl, tr, br, bl]` and stroke AA mirror automatically with 0 WGSL changes `[V Probe 1]`. | **None in `scene.wgsl`**. Note `translationOnly` (`scene.wgsl:71` `[V]`) checks `abs(i.xform.x - 1.0) < 1e-6`, so `flip_x` (`xform.x = -1.0`) skips `OUTLINE`/`GLYPH` positive-origin snap; extend `OUTLINE` pixel snap to axis-aligned flips (`abs(abs(xform.x) - 1.0) < 1e-6 && abs(xform.y) < 1e-6`). |
| **`lyon_tessellation` Paths (`paths.rs`, `scene.rs:105`)** | `RenderPipelineDescriptor.primitive` is `PrimitiveState::default()`, which sets `cull_mode: None` `[V scene.rs:105]`. Clockwise/counter-clockwise winding reversal under `det = -1` does **not** cull triangles `[V Probe 1]`. Local-space mesh cache `(NodeId, rev)` stays valid across flips! | **None in `paths.rs` or `scene.rs`**. |
| **`linesweeper` Booleans (`path.rs:335-386`)** | `kurbo::Affine::new(transform.coefficients()) * outline(node)` reverses contour orientation when `det < 0`, changing winding `+1 -> -1`. Because `path.rs:352` `[V]` self-unions each operand individually (`NonZero`: `winding != 0`; `EvenOdd`: `winding % 2 != 0`) *before* combining with `Rule::EvenOdd`, flipped operands work unchanged `[V Probe 1]`. | Add unit test `boolean_with_flipped_path_and_rect`. |
| **Analytic Clip Chain (`snapshot.rs:363`, `scene.wgsl:224-236`, `effects.wgsl:21-36`)** | `Affine::inverse()` divides by `det` (`det.abs() == 1.0 > EPSILON`, `geometry.rs:68-80` `[V]`). `q = c.inv * world` maps world fragments back into `[0, w] × [0, h]` clip-local space, mirroring asymmetric corner radii accurately `[V Probe 1]`. CPU `clip_contains` (`snapshot.rs:907-933` `[V]`) uses the same `clip.inv.apply(p)`. | **None**. |
| **Gradients & Image UVs (`scene.wgsl:184-222`)** | `paint()` evaluates `p = v.local + v.halfSize` in `[0, size]`. Under `flip_x`, local `0 -> w` maps right-to-left on screen, mirroring linear/radial gradients and `Fill`/`Fit`/`Crop`/`Tile` image UVs `[V Probe 1]`. `textureSampleGrad` (`scene.wgsl:204` `[V]`) is sign-invariant for isotropic mip LOD. | **None**. |
| **Resize & Rotate Handles (`snapshot.rs:525-579`, `tools.rs:888-925`, `canvas.rs:19-35`)** | 1. **`tools.rs:913` BUG `[V]`:** `rotated_resize_patch` computes `offset` with `Affine::rotate_deg(n.rotation)` *without* `S(sx, sy)`, causing the opposite corner to jump by `width`/`height` when resizing a flipped node! <br> 2. **Multi-selection box (`snapshot.rs:469-473` `[V]`):** `rotation_deg()` returns `θ + 180°` on `det < 0`. <br> 3. **Resize cursors (`canvas.rs:29-33` `[V]`):** `TopLeft` on a `flip_x` node sits at world top-right, so static `NwseResize` points perpendicular to the drag diagonal! | 1. Multiply `rot` in `tools.rs:913` by `Affine::scale(sx, sy)`. <br> 2. Use `decompose_o2()` in `snapshot.rs`, `document.rs:518-602`, and `tools.rs:780, 1020`. <br> 3. Compute `CursorKind::Resize` from quantized world angle of `(handle_pt - box_center)` (`0°/180° -> Ew`, `45°/225° -> Nwse`, `90°/270° -> Ns`, `135°/315° -> Nesw`). |
| **Text Glyphs (`stream.rs:413-448`)** | Passing `item.transform` (`det < 0`) to `GLYPH` / `COLOR_GLYPH` visually mirrors glyphs, decorations, and `TextGeometry` caret/selection overlays. In Figma `[U]`, flipping a Text layer (or an enclosing Frame/Group) visually mirrors the glyphs (`transform = [[-1, 0, tx], [0, 1, ty]]`), whereas unmirrored box-only flip would desynchronize text inside a flipped component/frame and break `Parley` hit-testing. Shader cost of visual mirror is **zero** (`xform` already applied in `vs`). | Keep **visual glyph mirror** (Figma parity, 0 shader cost); confirm in §12 U3 alongside world-space vs local-transformed shadow offset. |

---

## 4. Focus Area #2: Multi-Effects (`effects` Stack) & W3C 16 Blend Modes

### 4.1 Unified `effects` & `blend_mode` Data Model
```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    PassThrough, // Default on containers; treated identically to Normal on leaf nodes (or explicit Normal default on leaves, §12 U4)
    Normal,
    Darken,
    Multiply,
    ColorBurn,
    Lighten,
    Screen,
    ColorDodge,
    Overlay,
    SoftLight,
    HardLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    DropShadow(DropShadow),   // color, x, y, blur (0..=256), spread (-128..=128), visible
    InnerShadow(DropShadow),  // color, x, y, blur (0..=256), spread (-128..=128), visible
    LayerBlur(Blur),          // radius (0..=256), visible
    BackgroundBlur(Blur),     // radius (0..=256), visible (disallowed on Group)
}
```
- **Validation (`model.rs`):** `effects.len() <= 16`; at most 1 `LayerBlur` and 1 `BackgroundBlur` per node (or Inspector prevents duplicates and validation rejects `> 1` with `Validation { path: "effects" }`); `Group` nodes allow `LayerBlur` (and `DropShadow`? Wait: in Figma groups can only have Layer Blur or PassThrough/BlendMode unless framed; keeping `Group` restricted to `LayerBlur` matches `model.rs:758` `[V]`, or allowing group raster `DropShadow` via `Op::Push` is trivial if desired).

### 4.2 Inner Shadow Architecture: Hybrid Analytic + Rasterized (`options`)
- **Option A (Rasterize every node with an Inner Shadow through `Effects` offscreen passes):** Uniform, *but* breaks the 1× direct fast path for common UI buttons/inputs with inset shadows (`3–5` extra render passes per button!).
- **Option B (Analytic SDF only):** Cannot render inner shadows on `Text`, `Path`, or `Paint::Image` with alpha cutouts.
- **Option C (Recommended — Hybrid Analytic Fast Path + Compact-Support Rasterized Path):**
  1. **Analytic Fast Path (`Rectangle`, `Frame`, `Instance`, `Ellipse` without translucent `Paint::Image`):**
     - Paint order per node: `[BackgroundBlur]` -> `[DropShadows (0..N)]` -> `[Fills]` -> **`[InnerShadows (0..M)]`** -> `[Stroke]`.
     - Uses existing `112 B` `Instance` struct (`kind = INNER_SHADOW = 8u`, `rect = [0, 0, w, h]`, `radii = shape.radii`, `outer = s.spread`, `sigma = s.blur * 0.5`, `_pad[0..2] = [s.x.to_bits(), s.y.to_bits()]`).
     - In `scene.wgsl`:
       - Rounded box: contract `hi = h - vec2f(spread_px)`, `ri = clamp(select(vec4f(0.0), r - vec4f(spread_px), r > vec4f(0.0)), vec4f(0.0), vec4f(min(hi.x, hi.y)))`; if `hi.x <= 0 || hi.y <= 0`, `mask = coverage`; else `mask = saturate(1.0 - boxShadow(p - offset_px, hi, ri, sigma_px)) * coverage`.
       - Ellipse: `hi = h - vec2f(spread_px)`; `mask = saturate(1.0 - cdf(-ellipse(p - offset_px, hi) / sigma_px)) * coverage`.
     - When `InnerShadow`s are present AND `node.stroke` is active, `Stream::item` emits `SHAPE` (fills only, `stroke = 0`), then `M` `INNER_SHADOW` instances, then `SHAPE` (stroke only, `count = 0, stroke = s.width`).
     - **Cost:** **0 extra render passes, 0 `T_scene` allocation, `< 1 LSB` error (`0.809 / 255` max diff `[V]` Probe 2)!**
  2. **Rasterized Mask-Inverted Path (`Path`, `Text`, and `Paint::Image` nodes):**
     - Emits `Op::InnerShadow { bounds: item.aabb, shadow, mask: fill_batches, clip }` **after** drawing the node's fills and **before** drawing the node's stroke!
     - **Infinite-Exterior Identity (`first-principles`):** Blurring `1 - erode(M, spread)` directly on a finite texture fails at texture borders unless padded and clamped. Instead, by Gaussian linearity `G_σ * (1 - erode(M, spread)) = 1 - G_σ * erode(M, spread)`:
       1. Draw `mask` into tight `orig_mask` surface (`area(item.aabb, 0.)`, `pad = 0` because inner shadow is clipped to `orig_mask`!).
       2. Run existing `self.blur(orig_mask.clone(), shadow.blur, -shadow.spread, false)` (`effects.wgsl:62-71` *already implements negative-spread erosion* `min(alpha, v)` with `0.0` exterior `[V]`!).
       3. Composite onto `dst` with `Filter { inner_shadow: Some((shadow, &orig_mask)) }`: sample `blurred` at `xy - offset_px / step` (`0.0` out-of-bounds -> `1.0 - 0.0 = 1.0`), multiply by `orig_mask.a`: `p.tint * (1.0 - blurred_shifted_a) * orig_mask.a * coverage`!

### 4.3 W3C 16 Blend Modes on Pooled `T_scene` (`[V]` Probe 2)
- **Fast-Path Invariant:** `Stream::build` checks `has_non_normal_blend`. When every visible node has `PassThrough`/`Normal` (and no blurs, raster shadows, or isolated opacity `< 1`), `stream.ops` remains **empty** and `SceneRenderer::draw` takes the M0–M1b 1× / 4× MSAA direct target pass (`scene.rs:440-492` `[V]`).
- **Backdrop Read Without WebGPU Read-Write Hazard:**
  - Any node (or container) with active `blend_mode` (`Darken`..`Luminosity`) enters `chain` in `Stream::build`, opening `Op::Push { bounds, opacity, radius, blend_mode, clip }`.
  - On `Op::Pop`, after optional `self.blur(dst, radius, 0., false)`:
    - If `blend_mode` is `Normal`/`PassThrough`: unchanged M1c single `filters.over` pass (`BlendState::PREMULTIPLIED_ALPHA_BLENDING`).
    - If `blend_mode` is one of the 15 non-Normal W3C modes:
      1. Compute `tile` = intersection of `blurred.area` with `parent.area` in `parent` texels (`x, y, w, h`). If empty, skip.
      2. Copy `(x, y, w, h)` from `parent.tex` into a pooled `backdrop` surface (`self.surface(tile_area, 1)?`) via `encoder.copy_texture_to_texture` (same zero-shader-overhead DMA copy used by `Op::Backdrop` at `effects.rs:569` `[V]`).
      3. Run `self.blit` onto `parent.view()` with `LoadOp::Load`, `filters.replace` (`blend: None`), and `p.set_scissor_rect(x, y, w, h)`, executing `compositePremul(mode, dst_pm, src_pm)` in `effects.wgsl` (`[V]` Probe 2: exact W3C separable & non-separable HSL math, `ab == 0 => src_pm`, `as == 0 => dst_pm`, clamped `0 <= cr <= ar`).
- **GPU Pass Budget Analysis:**
  - SDF node with 3 DropShadows + 2 InnerShadows + Normal blend: **0 offscreen passes** (all analytic in 1 main pass).
  - Node with non-Normal BlendMode: **2 passes** (1 tight AABB draw into `layer` + 1 `copy_texture_to_texture` & scissored `replace` composite).
  - Path/Text node with `K` raster DropShadows + `M` raster InnerShadows: `1` shared `orig_mask` rasterization pass (reused across all `K + M` shadows!) + `(2..4) × (K + M)` separable blur/spread passes + `1` composite pass per shadow. Sharing `orig_mask` across multiple shadows on the same node saves `K + M - 1` geometry passes!

---

## 5. Focus Area #3: Color Emoji RGBA8 Atlas & Rich Text Spans/Decorations

### 5.1 Rich Text Span Model (`options`)
- **Option A (Tree of `Vec<StyledRun { text, style }>`):** Breaks `query_nodes{text_contains}`, `InlineSink` plain-string binding (`App.tsx:26` `[V]`), and `EditText` scalar indices.
- **Option B (Recommended — `content: String` + Canonical Scalar-Indexed `spans: Vec<TextSpan>`):**
  - `NodeKind::Text` gains `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub spans: Vec<TextSpan>` (plus node-level defaults `italic: bool`, `underline: bool`, `strikethrough: bool`).
  - `TextSpan { start: usize, end: usize, style: TextSpanStyle }` where `start < end <= content.chars().count()`, sorted, non-overlapping, and coalesced.
  - `TextSpanStyle` carries optional overrides: `font_family`, `font_size`, `font_weight`, `italic`, `fill` (`#rrggbbaa`), `letter_spacing`, `line_height`, `underline`, `strikethrough`.
  - **Parley 0.14 Shaping (`crates/kyanbasu-core/src/text.rs`):**
    - Change `type Brush = [u8; 4]` (`text.rs:11` `[V]`) cleanly: root `b.push_default(StyleProperty::Brush(base_color))` + for each `span` convert scalar `[span.start, span.end)` via `scalar_byte(content, ...)` to UTF-8 byte range `byte_range` and call `b.push(StyleProperty::..., byte_range)`!
    - Include `spans` (hashed) in `LayoutKey` (`text.rs:81` `[V]`) so `TextService.cache` invalidates on span edits.
  - **Mutation & Editing:**
    - `EditText { id, start, end, text }` splices `spans` automatically (extending the style at `start.saturating_sub(1)` across inserted characters and coalescing).
    - New `Command::StyleTextRange { id: NodeId, start: usize, end: usize, style: TextSpanStylePatch }` (recorded under `OverrideField::TextSpans` on component instances!).
    - In `<InlineSink>` (`App.tsx`) + `Inspector.tsx`: `Cmd+B` (toggle 700/400 weight), `Cmd+I` (toggle italic), `Cmd+U` (toggle underline), and Inspector Typography controls dispatch `StyleTextRange` on `[anchor.min(caret), anchor.max(caret))` whenever an inline text selection is non-empty!

### 5.2 Dual-Format R8 + RGBA8 Atlas Without Batch Splitting (`[V]` Probe 3)
- **Comparison of Batching Designs (`options`):**
  - *Single-slot `@group(1)` (`@binding(0)` switches between R8 and RGBA8 pages):* Zero layout change, but splits `"Hi 🎨 Bold 🚀!"` into 5 draw calls.
  - *Dual-slot `@group(1)` (Recommended, verified on Metal in Probe 3 `[V]`):*
    - `@group(1)` entries: `@binding(0) var atlas: texture_2d<f32>` (`R8Unorm` glyph page or `Paint::Image` mip chain), `@binding(1) var atlasSampler: sampler`, `@binding(2) var colorAtlas: texture_2d<f32>` (`Rgba8Unorm` premultiplied emoji page).
    - `Atlas` manages `mono_pages: Vec<Page>` (`R8Unorm`, `1024²`) and `color_pages: Vec<Page>` (`Rgba8Unorm`, `1024²`, lazily allocated on first `Content::Color` glyph, using a permanent `1×1` transparent `Rgba8Unorm` placeholder texture when `color_pages` is empty — **0 extra memory for non-emoji scenes**!).
    - `Batch` tracks `mono_page: Option<usize>` and `color_page: Option<usize>`. Consecutive `SHAPE`, `SHADOW`, `INNER_SHADOW`, `GLYPH` (mono), `COLOR_GLYPH` (emoji), and decoration instances merge into **one single batch** whenever `(mono_page, color_page)` are compatible (`None` or matching)!
- **Swash Color Emoji Rasterization Details (`[V]` Probe 3):**
  - Sources: `&[Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit), Source::Outline]`.
  - When `image.content == Content::Color`:
    1. Force subpixel `bin = 0` (`phase = 0.0`) so each emoji caches once per `ppem` instead of 4× across subpixel bins.
    2. **Premultiply RGB by A** (`(c as u16 * a as u16 + 127) / 255`) during the 1px-gutter copy into the `Rgba8Unorm` upload buffer (`[V]` Probe 3 proved `swash` returns straight RGBA8).
    3. Skip `scene.wgsl:76` native-mask pixel rounding when `kind == COLOR_GLYPH` is scaled from a `BestFit` strike (`size.x * camera.zoom != i.radii.z`), and in fragment shader:
       - Mask mode (`camera.pad.x == 1.0`): `return vec4f(texel.a * clipCoverage)` (accurate emoji drop/inner shadows!).
       - Color mode: `return texel * (i.opacity * clipCoverage)` (ignores monochrome text fill color while respecting node/span opacity!).
- **Underline & Strikethrough Geometry (`[V]` Probe 3):**
  - Extract from Parley `GlyphRun`: `gr.style().underline` and `gr.style().strikethrough` with metrics `fm = gr.run().font_metrics()`.
  - Y-position in node-local y-down points: **`y = gr.baseline() - offset`** (`fm.underline_offset` is negative below baseline; `fm.strikethrough_offset` is positive above baseline `[V]` Probe 3!), `x = gr.offset()`, `w = gr.advance()`, `h = size.max(1.0 / zoom_or_1.0)`.
  - Emit as `SHAPE` instances with solid `Brush` matching `decoration.brush` immediately after (for strikethrough) or before/after (for underline) the run's glyphs in `Stream::item`, inheriting `item.transform`, `item.clip`, shadows, blurs, and exports!

---

## 6. Focus Area #4: Rulers, Layout Grids & Smart Guides + SVG Export/Import

### 6.1 Rulers, Layout Grids & Smart Guides Overlay Architecture
- **100% GPU 1× Overlay Pass (`SceneRenderer::draw` `scene.rs:493-499` `[V]`):**
  - Keeps `<Canvas>` at `(0, 0)` of the workspace center pane (preserving view-space hit coordinates whether rulers are shown or hidden) and avoids 1-frame JS bridge lag and `NSView` allocations during 120Hz pan/zoom.
  - Because `Offscreen::render_png` passes `DrawOptions { overlays: false, .. }` (`offscreen.rs:164-167` `[V]`), **Layout Grids, Smart Guides, and Rulers never leak into `export_png` / `export_svg`**.
- **Three Overlay Layers (back-to-front in the 1× `ui` pass when `opts.overlays == true`):**
  1. **Frame Layout Grids (`Frame.layout_grids: Vec<LayoutGrid>`, toggle `EditorState.show_layout_grids: bool`, `Ctrl+G`):**
     - Supports `Uniform { size }`, `Columns { count, align, width, gutter, offset }`, `Rows { count, align, height, gutter, offset }`, `color` (`#ff00001a`), `visible`.
     - Emitted in `stream::overlays` as translucent world-space `SHAPE` bands/hairlines carrying the owning Frame's `clip: Option<u32>` (`ClipGpu`), so rotated/rounded frames clip their layout grids cleanly at rounded corners!
     - For `Uniform` grids zoomed out where `size * camera.zoom < 4.0` px, step by `2^k` (or fade out) to prevent moiré aliasing and cap instance emission.
  2. **Smart Guides & Equal-Spacing Hints (`crates/kyanbasu-core/src/snap.rs`, active during `Action::Transform` & `Action::Draw`, suppressed while `modifiers.meta` held):**
     - Collects `<= 64` nearest visible sibling boxes + parent frame inner/padding/layout-grid edges in world/parent space.
     - Threshold: `5.0 / camera.zoom` world pt.
     - Snaps `{min, center, max}` on X and Y independently + equal gaps (`|gap_1 - gap_2| <= 5.0 / zoom`), populating `Overlay.guides: Vec<(Point, Point)>`, `Overlay.snap_markers: Vec<Point>`, and `Overlay.distance_pills: Vec<DistancePill>`.
     - Distance pills render a rounded `#ff3366ff` `SHAPE` badge + crisp white `GLYPH` digits shaped from bundled `Inter-Regular.ttf` (`text.rs:101` `[V]`)!
  3. **Canvas Rulers (`EditorState.show_rulers: bool`, `Shift+R` / `View -> Show Rulers`):**
     - Top (`height = 20pt`) and Left (`width = 20pt`) screen-space `SHAPE` bars (`xform = identity`, `camera`-inverted or view-space flag), selection world-AABB projection highlight tint, adaptive `1/2/5 × 10^k` tick marks (`STEM`), top-left `20×20` corner cap, and `Inter` `GLYPH` coordinate numbers.

### 6.2 SVG Export Geometry Fidelity & Zero-New-Crate SVG Import (`[V]` Probe 4)
- **SVG Export (`crates/kyanbasu-core/src/svg.rs`, pure CPU, `< 1 ms`):**
  - **Shapes & Flips:** `transform="matrix(a b c d e f)"` carries `rotation` + `flip_x`/`flip_y` (`det < 0`) natively. Uniform-radius `Rectangle`/`Frame` -> `<rect rx="r"/>`; asymmetric `corner_radius` `[tl, tr, br, bl]` -> exact `path::outline` cubic `<path/>`; `Ellipse` -> `<ellipse/>`; `Path` -> `<path fill-rule="..."/>`.
  - **Exact Stroke Align Mapping:** SVG strokes are always centered. `StrokeAlign::Center` -> native `stroke-width`; `StrokeAlign::Inside` -> `<clipPath>` of outline + `stroke-width = 2*w`; `StrokeAlign::Outside` -> `<mask>` subtracting black shape from white bounds + `stroke-width = 2*w`.
  - **Paints:** Gradients MUST emit **`gradientUnits="userSpaceOnUse"`** with `(x1, y1) = (from.x * w, from.y * h)`, `(x2, y2) = (to.x * w, to.y * h)` to match `scene.wgsl:207-211` `[V]` exact local-space perpendicular projection on non-square shapes! Multi-fills emit stacked `<use>` layers; `Paint::Image` emits embedded `data:image/...;base64,...` `<pattern>` / `<image>`.
  - **Clips, Masks, Effects & Blends:** Rounded/rotated `clip_content` frames emit `<clipPath>` chains; `BlendMode` emits `style="mix-blend-mode: ..."` (and `isolation: isolate` on isolated containers); `DropShadow` / `InnerShadow` / `LayerBlur` emit standard SVG `<filter>` graphs (`feMorphology` + `feGaussianBlur` + `feOffset` + `feColorMatrix` + `feComposite` / `feMerge`); `BackgroundBlur` emits CSS `backdrop-filter: blur(...)`.
  - **Rich Text & Emoji:** Semantic `<text>` + `<tspan>` runs (with `underline` / `line-through`) by default, plus optional `outline_text: bool` converting monochrome runs to `<path>` via `swash::scale::Scaler::scale_outline` and `Content::Color` emojis to inline PNG `<image>` elements.
- **SVG Import (`roxmltree = "=0.21.3"` + `kurbo = "=0.13.2"`, `added=0, removed=0` `[V]`):**
  - Security bounds: input `<= 8 MiB`, XML tree depth `<= 48`, zero external file/network entity fetches.
  - Preserves editable primitives (`<rect>` -> `Rectangle` with `corner_radius`, `<circle>`/`<ellipse>` -> `Ellipse`, `<g>` -> `Group`, `<svg>` -> `Frame`, `<path>`/`<polygon>`/`<polyline>`/`<line>` -> `Path` via `path::refit`, `<text>`/`<tspan>` -> `Text` + `spans`, `<defs>` `<linearGradient>`/`<radialGradient>`/`<clipPath>`). Non-orthogonal (sheared / non-uniformly scaled) transforms on shapes convert cleanly to `Path` via `kurbo::Affine * outline`.
- **Export Presets (`NodeInit.export_presets: Vec<ExportPreset>`):**
  - `{ format: png | svg | jpg, scale: f64, suffix: String }`, Inspector `Export` panel (`+`, preset rows, batch export folder/file dialog), and MCP `export_svg` + `export_node_presets` tools (enforcing `AgentKind::Acp` `user_only` on filesystem paths).

---

## 7. Remaining Pillars: M1 Debt, Multi-Page, Ergonomics & Tokens/Variants

### 7.1 Pillar 1: M1 Tech Debt & R12 10k Incremental Dirty-Source Normalize
1. **R12 Fix (`<= 0.5 ms` normalize target at 10k):**
   - Root cause (`components.rs:488, 601` `[V]`, `document.rs:184` `[V]`): full 10k scans in `settle()` + 9,900-node `matching_tree` walk + unconditional `subtree(top)` `Arc` capture (`2.612 ms` median `[V m1d/review.md:57]`).
   - Design:
     - Track `dirty_ids: BTreeSet<NodeId>` in `Document::edit(id, rev)` (`document.rs:127` `[V]`).
     - Scope `path::refit` and `layout::measure_leaves` to `dirty_ids` (full scan only on `Document::open`).
     - Build/maintain reverse `source -> SmallVec<[NodeId; 4]>` map: when `dirty_ids` contains only property-only edits (no `children()` change), propagate **directly to `by_source[dirty_id]`** (`99` nodes in `components_10k` instead of `9,900`!), and capture `originals` in `subtree(top)` **only** when `top` contains an `AutoLayout` frame or `Group`!
2. **Async UI Image Decode:** Convert `Kyanbasu::import_image` and `Kyanbasu::load_image` (`ext/kyanbasu-native/src/bridge.rs:469-485` `[V]`) to `pub async fn` running `Session::load_image` on a background worker thread.
3. **All M1c / M1d / M1-live Review Non-Blocking Fixes (`[V]`):**
   - `session.rs:451-452`: return `(String, Arc<ImageData>)` from `ImageStore::insert` to eliminate Stop+Save `.expect("just inserted")` race (`m1c/review.md:42` `[V]`).
   - `image.rs:137`: return `Validation { path: "image.dimensions" }` on JPEG headers `> 8192` (`m1c/review.md:46` `[V]`).
   - `effects.rs:235, 338`: intersect `Op::Push`/`Op::Shadow` `Area` with visible parent bounds + pad and clamp `Op::Backdrop` scissor (`m1c/review.md:49-50` `[V]`).
   - `paint_edit.rs:50` & `model.rs:669`: fix `Paint::Image` endpoint error message & `(v as f32).is_finite()` check (`m1c/review.md:51,53` `[V]`).
   - `document.rs:461`: convert `SizingMode::Hug -> Fixed` on `BooleanNodes` output `Path` (`m1d/review.md:58` `[V]`).
   - `components.rs:40`: preserve `Layout`/`ClipContent` overrides across `(Instance, Frame)` after inner-instance detach (`m1d/review.md:59` `[V]`).
   - `document.rs:538-648`, `tools.rs:620`, `text.rs:122`, `Inspector.tsx:106,517`, `editor.ts:249`, `menu.ts:78`, `input.rs:978`: fix phantom flow `X`/`Y` overrides, `Fill` `Group` resize -> `Fixed`, mid-gesture `Hug` text wrap, `Instance` Inspector `Radius`/`FrameLayout`, standalone instance `Create Component`, `Select All` `rAF` cancel, and `points` `PointerCancel` unit test (`m1d/review.md:61-64`, `review-live-fixes.md:77-78` `[V]`).

### 7.2 Pillar 2 & Pillar 3: Multi-Page + Desktop Editing Ergonomics
- **Multi-Page:** `Document.pages: Vec<Arc<Page>>`, `Node.page: PageId`, `EditorState.active_page: PageId` + `page_cameras: BTreeMap<PageId, Camera>`. Commands: `create_page`, `rename_page`, `reorder_page`, `duplicate_page`, `delete_page` (runs `guard_delete` for cross-page component instances!), `set_page_background`, `set_active_page`. UI: collapsible `Pages` header list above `Layers` + page background color picker in empty-selection `Inspector`.
- **Desktop Ergonomics (`nsh 0.10.1` `[V]`):**
  - System clipboard JSON envelope (`{"kyanbasu_clipboard": 1, "nodes": [...], "images": {...}}`) via `Clipboard.writeText`/`readText`.
  - Focus-reactive `Edit` menu (`{ role }` when `<Input>`/`InlineSink` focused, canvas `Cut`/`Copy`/`Paste`/`Duplicate` otherwise `[V chrome.rs:2131]`).
  - Paste priority `readText` -> `readFiles` -> `readImage` (defeating macOS Finder `public.tiff` file-icon trap `[V system.rs:1701-1784]`).
  - `<Canvas onFileDragEnter onFileDragLeave onFileDrop>` placing dropped PNG/JPEG/SVG files at exact drop world coordinates.
  - `<Canvas onContextMenu>` + `Menu.popup(items, e.pagePosition)` + z-order commands (`bring_to_front`, `bring_forward`, `send_backward`, `send_to_back`), testable headlessly via `app.rightClick` & `app.chooseMenuItem` `[V]`.

### 7.3 Pillar 8: Design Tokens / Variables & Modes + Component Sets / Variants & Properties
- **Variables & Modes (Normalize Pass 0a Write-Through):**
  - `Document.variables: Arc<VariableStore>` (`collections: Vec<VariableCollection>`, `variables: BTreeMap<VariableId, Variable>` supporting `Color`, `Number`, `String`, `Boolean` + cycle-checked `Alias(VariableId)`).
  - `NodeInit.variable_modes: BTreeMap<CollectionId, ModeId>` (inherited down ancestor chain!) + `NodeInit.bindings: BTreeMap<BindTarget, VariableId>`.
  - **Pass 0a (`resolve_variables`)** writes resolved values directly into `NodeInit` fields *before* Pass 0 (text measure) and Pass 1 (auto layout), and re-evaluates inside Pass 4 (`sync_instances`) under each instance's inherited mode context! Undo remains `Arc` swaps (`Entry` swaps `Arc<VariableStore>` + changed `Arc<Node>`s).
- **Component Sets / Variants & Component Properties:**
  - `ComponentDef` extends to `Single { description, properties }` | `Set { axes, default_variant, description, properties }` | `Variant { values, description }`. A Component Set is a `Frame` (using Auto Layout!) whose children are Variant Main `Frame`s.
  - `ComponentPropertyDef` supports `Boolean`, `Text`, and `InstanceSwap`, linked via `NodeInit.component_links` on main descendants and valued via `Instance.property_values`.
  - Switching variants (`SwapInstance` / `SetInstanceProperties`) remaps `Instance.component` to the matching variant `Frame` while translating `overrides` across matching descendant layer names!

---

## 8. Phase Plan (M2a–M2d), Concrete M2a Node Breakdown & Risk Register

### 8.1 Phase Breakdown (M2a–M2d)

| Phase | Schema | Pillars & Scope | New Crates | Key Acceptance Gates |
|---|---|---|---|---|
| **M2a** | **v6** (`m1d-v5.kyan` frozen first) | **Pillar 1** (M1 tech debt, R12 `<=0.5ms` 10k dirty-source normalize, async UI image decode, all M1c/M1d/live review edge fixes) + **Pillar 2** (Multi-Page + cross-page components) + **Pillar 3** (Clipboard copy/cut/paste nodes & images, Finder file drop, right-click context menu, z-order) | **0** (`added=0, removed=0`) | `components_10k` normalize `<= 0.5 ms` & `Scene::build <= 2.0 ms`; v1–v5 -> v6 migration; cross-page instance sync & `DeletePage` guard; headless `nsh test` for Pages, right-click `Menu.popup`, `dropFiles`, clipboard; 4 standard gates green. |
| **M2b** | **v7** (`m2a-v6.kyan` frozen) | **Pillar 5** (`effects: Vec<Effect>` multi-DropShadow + analytic/raster InnerShadow + Layer/BackgroundBlur, W3C 16 Blend Modes on `T_scene`, `flip_x`/`flip_y` `O(2)` transforms, Classic Constraints with `gesture_start` baseline) + **Pillar 4** (Smart Guides, alignment/equal-spacing Snapping, GPU Rulers, Frame Layout Grids) | **0** (`added=0, removed=0`) | Metal pixel tests for all 16 W3C Blend Modes (`rgb <= a`), analytic vs raster InnerShadow, `det < 0` SDF/Path/Clip/Text, 1× fast-path preservation; Constraints gesture round-trip without clamp collapse; Smart Guide & Layout Grid tests. |
| **M2c** | **v8** (`m2b-v7.kyan` frozen) | **Pillar 6** (Rich Text `spans` via Parley 0.14, inline selection `StyleTextRange`, `Cmd+B/I/U`, underline/strikethrough, `swash` premultiplied RGBA8 Color Emoji dual-slot single-batch atlas) + **Pillar 7** (High-fidelity SVG Export, zero-new-crate `roxmltree`+`kurbo` editable SVG Import, node `export_presets` & batch export) | **0** (`roxmltree =0.21.3` already locked: `added=0, removed=0` `[V]`) | Metal 1-draw rich text + color emoji + decoration pixel tests; SVG export/import round-trip fidelity (inside/outside strokes, `userSpaceOnUse` gradients, clips, flips, rich text); `.svg` paste & Finder drop; panel `user_only` path guards. |
| **M2d** | **v9** (`m2c-v8.kyan` frozen) | **Pillar 8** (Design Tokens / Variables & Modes `Color`/`Number`/`String`/`Boolean` + aliases + Pass 0a write-through + container mode switching; Component Sets / Variants + `Boolean`/`Text`/`InstanceSwap` properties) + **Full M2 Live Desktop GUI Verification** (`apple-ship dev` + `cua-driver` + MCP/CLI + ACP) | **0** (`added=0, removed=0`) | Light/Dark container mode switch & undo `Arc::ptr_eq` idempotence; variant swap override survival; `InstanceSwap` cycle rejection; 10k R12 re-verification with tokens + variants; unlocked macOS live GUI verification sign-off. |

### 8.2 Concrete M2a Node Breakdown (~120-Minute Node Budget)

| Node | Scope | Files Touched & Deliverable Gates |
|---|---|---|
| **`m2a-0-foundation-debt`** | Copy M2 architecture & council reports to `docs/`; generate & commit `crates/kyanbasu-core/tests/fixtures/m1d-v5.kyan` **before schema v6**; land all M1c/M1d/live review non-blocking edge fixes (§7.1 item 3). | `docs/m2-architecture.md`, `crates/kyanbasu-core/{src/*,tests/*}`, `crates/kyanbasu-render/src/scene/effects.rs`, `src/panels/Inspector.tsx`, `src/store/{editor,menu,inline}.ts`. Lockfiles untouched; all existing + new regression tests green. |
| **`m2a-1-r12-async-images`** | R12 incremental dirty-source tracking (`Document::edit` dirty set, `by_source` leaf propagation, conditional `subtree(top)` `Arc` capture); async background `Kyanbasu::import_image` & `load_image` in `bridge.rs`. | `crates/kyanbasu-core/src/{document,components,layout,image,session}.rs`, `ext/kyanbasu-native/src/bridge.rs`, `src/store/editor.ts`. `--release` `components_10k` normalize median `<= 0.5 ms` recorded. |
| **`m2a-2-multipage-core-mcp`** | Schema `CURRENT_VERSION = 6` + `v5_to_v6` migration; `Page`, `Document.pages`, `Node.page`, `EditorState.active_page` & `page_cameras`; page commands (`create_page`, `rename_page`, `reorder_page`, `duplicate_page`, `delete_page`, `set_page_background`, `set_active_page`); cross-page component `guard_delete`; `history::Entry` page swaps; MCP `page` filter + `docs/agent-api.md`. | `crates/kyanbasu-core/src/{model,file,document,components,history,snapshot,session,command}.rs`, `crates/kyanbasu-agent/{src/tools.rs,tests/e2e.rs}`, `docs/agent-api.md`. All `v1..v5` fixtures migrate cleanly. |
| **`m2a-3-multipage-ui`** | Collapsible `Pages` panel above `Layers` (`add`, `rename`, `reorder`, `delete`, active switch), empty-selection page background picker in `Inspector.tsx`, cross-page `goToMain()` auto-page-switch, `!canEdit()` gating. | `ext/kyanbasu-native/src/bridge.rs`, `src/store/editor.ts`, `src/panels/{Layers,Inspector}.tsx`, `App.test.tsx`. |
| **`m2a-4-clipboard-drop`** | Clipboard node JSON envelope + embedded/cached `ImageStore` hydration + cross-doc instance auto-detach + smart `+16,+16` offset; focus-reactive `Edit` menu (`Cut`/`Copy`/`Paste`/`Duplicate`); paste priority `readText -> readFiles -> readImage`; `<Canvas onFileDragEnter/Leave/Drop>` at drop world coordinates. | `crates/kyanbasu-core/src/{clipboard.rs,command.rs,document.rs}`, `ext/kyanbasu-native/src/{bridge,canvas}.rs`, `src/store/{editor,menu}.ts`, `App.tsx`, `App.test.tsx`. |
| **`m2a-5-context-menu-zorder`** | Z-order commands (`ReorderNodes` / `BringToFront` / `BringForward` / `SendBackward` / `SendToBack` + `Cmd+]`/`Cmd+[`); `<Canvas onContextMenu>` hit-select promotion + `Menu.popup(items, e.pagePosition)`; full `nsh test` suite (`rightClick`, `chooseMenuItem`, `dropFiles`) + `docs/agent-api.md` closeout. | `crates/kyanbasu-core/src/{command,document,tools}.rs`, `src/store/{menu,context_menu}.ts`, `App.tsx`, `App.test.tsx`, `docs/agent-api.md`. |

### 8.3 Key Technical Risks & Mitigations
- **R15 (macOS Finder pasteboard icon trap):** Mitigated by strictly ordering paste `readText -> readFiles -> readImage` (`[V system.rs:1701-1784]`).
- **R16 (macOS AppKit `Edit` menu shortcut hijack of `<Input>`):** Mitigated by reactive `Edit` menu switching to `{ role }` whenever any `<Input>`/`InlineSink` holds focus (`[V chrome.rs:2131-2158]`).
- **R17 (`Scale` / `MinMax` Classic Constraints collapse during interactive resize to `0.01pt`):** Mitigated by evaluating constraints against `draft.gesture_start` baseline dimensions during active resize gestures (`session.rs:162` `[V]`).
- **R18 (GPU memory spike from stacked Multi-Effects + Blend Modes):** Mitigated by existing `384 MiB` `Effects.pool` + `2048px` step downsampling + `effects.len() <= 16` validation cap + sharing 1 `orig_mask` surface across all raster shadows on a node + keeping SDF multi-shadows (drop & inner) 100% analytic (`0` extra passes `[V]`).
- **R19 (`swash` color emoji white halo fringing & COLRv1 gaps):** Mitigated by premultiplying straight RGBA8 on upload (`[V]` Probe 3). Non-Apple custom COLRv1-only fonts fall back to monochrome outline unless `skrifa 0.44` color-painter is enabled (§12 U5).

---

## 9. USER DECISIONS NEEDED (For Merged `m2-architecture.md` §12)

Every item provides a concrete **Recommended Default** so the user can approve all defaults in one reply or override specific choices.

| # | Question | Options | Recommended Default | Blocks |
|---|---|---|---|---|
| **U1** | While an agent holds control, can the human viewer switch the active page? | **(a)** Controller-only (`SetActivePage` rejected while agent works, preventing viewer clicks from yanking the agent's active canvas/selection mid-turn); **(b)** Shared `view_only()` like zoom/pan | **(a) Controller-only during agent turns** (agents can still switch pages via `dispatch`, and viewers can switch freely as soon as the turn ends or `Stop` is pressed) | **M2a** |
| **U2** | Pasting a copied Component `Instance` into a different document (where its Main Component does not exist)? | **(a)** Auto-detach into a normal `Frame` preserving full visual appearance (keep live `Instance` when pasting within the same document); **(b)** Also copy hidden Main Component definition; **(c)** Reject paste | **(a) Auto-detach cross-document, keep live `Instance` same-document** | **M2a** |
| **U3** | Behavior of **Text glyphs** and **Shadow offsets `(x, y)`** under `flip_x` / `flip_y`? | **(a)** Glyphs visually mirror (`O(2)` matrix, Figma parity, 0 shader cost) while Drop/Inner Shadow `(x, y)` stay in **screen/world light-source space** (so flipping an icon doesn't invert the page's light direction); **(b)** Shadow `(x, y)` also flips/rotates in node-local space; **(c)** Text flips box alignment only without mirroring glyphs | **(a) Visual glyph mirror + world-space shadow `(x, y)` light direction** (note: changes M1 U6 rotated shadow offset to standard screen-space light source in v7, or keep rotation-only if vetoed) | **M2b** |
| **U4** | Default `BlendMode` on containers (`Group`, `Frame`, `Instance`)? | **(a)** `PassThrough` (child `Multiply`/`Screen` blends against canvas backdrop unless container has `opacity < 1`, `LayerBlur`, or explicit `Normal`/other `BlendMode` — Figma parity + preserves 1× fast path); **(b)** Always isolate containers (`Normal`) | **(a) `PassThrough` default on containers (`Normal` on leaf nodes)** | **M2b** |
| **U5** | Color Emoji format coverage in M2c? | **(a)** `swash 0.2.11` (`sbix` Apple Color Emoji + `CBDT` + `COLRv0`, 0 new crates, verified on macOS `[V]`); **(b)** Also write a custom `skrifa 0.44` `ColorPainter` for `COLRv1` gradient vector emoji fonts | **(a) `swash 0.2.11` (`sbix` + `CBDT` + `COLRv0`)** | **M2c** |
| **U6** | SVG Import architecture & fidelity trade-off? | **(a)** Zero-new-crate `roxmltree =0.21.3` + `kurbo =0.13.2` (`added=0, removed=0` `[V]`) importing editable `Frame`/`Group`/`Rectangle` (with radii)/`Ellipse`/`Path`/`Text` + gradients/clips and returning structured warnings for unsupported CSS `<style>`/filters/remote URLs; **(b)** Add `usvg` (~15+ crates, flattens shapes/text into raw paths) | **(a) Zero-new-crate editable `roxmltree` + `kurbo` importer** | **M2c** |
| **U7** | SVG Export text representation? | **(a)** Emit semantic `<text>`/`<tspan>` by default, with optional `outline_text: bool` on `export_svg` / `ExportPreset` to emit `<path>` glyph outlines; **(b)** Always outline text to `<path>` | **(a) `<text>`/`<tspan>` default + `outline_text: bool` option** | **M2c** |
| **U8** | Design Token / Variable types in M2d? | **(a)** All 4 types (`Color`, `Number`, `String`, `Boolean`) with modes (`Light`/`Dark`), aliases, container `variable_modes` inheritance, and Normalize Pass 0a write-through; **(b)** `Color` + `Number` + `String` only | **(a) All 4 types (`Color`, `Number`, `String`, `Boolean`)** | **M2d** |
| **U9** | Component Sets / Variants container model & override preservation on variant swap? | **(a)** Frame-backed `ComponentDef::Set` (uses Auto Layout, 0 new `NodeKind`) containing Variant Main `Frame`s, preserving overrides across variant swaps by matching child layer `name` + kind; **(b)** Dedicated `NodeKind::ComponentSet` + explicit slot IDs | **(a) Frame-backed `ComponentDef::Set` + name-matched override transfer** | **M2d** |
