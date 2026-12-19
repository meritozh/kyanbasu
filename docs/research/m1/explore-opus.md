# Kyanbasu M1 architecture proposal (council: explore-opus)

Date 2026-12-20. Repo HEAD `213d550` (main, clean). The repo was read only. All scratch work is under
`/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/opus/`.

**Labels.** **[V]** means verified in this run (code read with `path:line`, or a command output quoted).
**[U]** means unverified: a design assumption, behaviour not yet run, or a claim about Figma's behaviour.
REG means `~/.cargo/registry/src/mirrors.ustc.edu.cn-38d0e5eb5da2abae`.

---

## 0. Executive summary

1. **Transform model.** Add `rotation` (degrees, clockwise in y-down space, about the box centre) to every node.
   `x, y, width, height` stay the unrotated, parent-relative box, so every M0 file is a valid `rotation = 0`
   document. Core computes world transforms with `kurbo::Affine`. Hit-testing, clipping and the
   selection overlay move from axis-aligned `Rect` math to oriented boxes plus an **analytic clip chain**
   evaluated in the shader. The scissor stays as a culling bound.
2. **Containers.** `NodeKind::children()` generalises from "only frames" to *containers*: Frame, Group (M1a),
   Boolean (M1b), and Component/Instance frames (M1d). A **group** is an auto-fit container. Its box is
   recomputed by a new **post-command normalisation pass** (`Document::normalize`). The same pass later runs
   auto layout, boolean box fit and component sync, so every derived geometry change goes into the same
   undo `Entry` as the edit that caused it.
3. **Schema.** Bump the file version by one per run (v2 M1a … v5 M1d). `migrate()` steps run on the
   JSON `Value` before deserialisation. A committed M0 fixture proves old files open.
4. **Render.** M1a adds a per-instance world transform and a clip-chain index (still one scene pass plus an
   overlay pass). M1b adds a CPU coverage-mask path through **zeno**, already in both lockfiles via swash.
   It reuses the glyph-atlas machinery. M1c adds an offscreen layer graph (intermediate canvas texture, pooled
   layer textures, downsample + separable Gaussian) for layer blur, background blur, text/path shadows and
   correct group opacity.
5. **Text editing.** Use a **hidden nsh `input()` as the IME/keyboard sink** and render text, caret, selection
   and composition with parley in the canvas. The edit is a gesture. `acquire` commits an idle text edit
   instead of returning `busy`, but returns `busy` during IME composition.
6. **Images.** Images are a `Paint::Image` variant referencing a content hash (`sha256`, already locked) in an
   immutable blob store outside undo. **The user decides the storage format.** I recommend a macOS document
   package; embedded base64 and zip are the alternatives (§2.9).
7. **Dependencies (proved, §4).** Recommended exact pins: `kurbo =0.13.2`, `linesweeper =0.5.0`,
   `zune-jpeg =0.5.17`, and the already-locked `png =0.18.1`, `sha2 =0.11.3`, `zeno =0.3.3`. They add
   5 packages to each lockfile with **0 removed lines** and one `wgpu 30.0.2`. One flag: linesweeper turns on the
   `serde` feature of the already-locked `arrayvec 0.7.9` and `smallvec 1.16.6`. No version moves, but two
   existing entries gain a `serde` edge. The council must accept this or take the fallback `i_overlay =9.3.0`,
   which changes no existing entry but loses curves. Auto layout: own engine recommended. taffy 0.16.1 is
   already locked through nsh-core and worked in the probe, but only with `taffy_tree`, which adds an edge
   to nsh's taffy entry.
8. **Phase order** M1a→M1d confirmed, with foundations pulled forward: M1a builds the transform, the clip
   chain and the normalisation pass. M1b builds the mask atlas that M1c's text shadows reuse.
   **Ask the user for the image-storage decision now** so M1c is not blocked.

---

## 1. What exists (map, verified)

| Area | Fact | Evidence |
|---|---|---|
| Node model | `NodeKind = Frame{children, clip_content} \| Rectangle \| Ellipse \| Text{..}`; only frames own children | `crates/kyanbasu-core/src/model.rs:119`, `:167` [V] |
| Common props | `NodeInit{kind, name, x, y, width, height, corner_radius, opacity, visible, locked, fills, stroke, shadow}`, `#[serde(default)]`, flattened into `Node{id, parent, rev}` | `model.rs:178`, `:216` [V] |
| Shadow on text forbidden | `validate` requires `!matches!(kind, Text)` for shadow | `model.rs:416` [V] |
| Version gate | `Document::validate` requires `version == 1`; open requires `data.version == 1`; save writes `self.version` | `document.rs:21`, `file.rs:89`, `file.rs:98` [V] |
| Import | only frames may carry `children` in the file | `file.rs:113`, `:125` [V] |
| World position | `ancestry()` sums parent `x, y` (pure translation) and checks inherited locks | `document.rs:86` [V] |
| Reparent | `MoveNodes{preserve_world}` re-bases `x, y` by translation only | `document.rs:234`, `:260` [V] |
| Undo | `Entry{label, origin, swaps: Vec<Swap{id, before, after}>, roots: Option<[Vec;2]>, names: [String;2], tokens}`: nodes, roots and the document name only | `history.rs:15-20` [V] |
| Scene | `Scene::build` walks the tree with accumulated origin, opacity, visibility, lock and an axis-aligned `clip: Option<Rect>` (intersection) | `snapshot.rs:178`, `:227` [V] |
| Clip use in core | `Geometry.clip`/`DisplayItem.clip` feed `hit()`, `frame_at()`, overlay handle visibility and `bounds(None)` | `snapshot.rs:15`, `:149`, `:249`, `:265`, `:451`, `:464` [V] |
| Opacity | per item `n.opacity * a.opacity`; no group compositing | `snapshot.rs:178`, `stream.rs:153` [V] |
| Hit-test | handles first (5 view px), then reverse paint order; rect/ellipse/rounded-rect point tests on world rects | `snapshot.rs:464`, `:488` [V] |
| Tool machine | `Action = Pan \| Draw \| Transform{nodes: Vec<Target{id, rect, local}>, bounds, handle, click, moved}`; resize scales world rects by `(sx, sy)` | `tools.rs:36`, `:54`, `:457` [V] |
| Viewer input | `lower_view` PointerDown = click selection only | `tools.rs:100`, `:115` [V] |
| Shortcuts | canvas shortcuts ignore any ctrl/meta/alt combination | `tools.rs:236`, `:258` [V] |
| Gate | agent origin → `check_agent`; non-agent origin while an agent controls → `agent_working` unless `view_only()` or `Input` | `session.rs:530` [V] |
| View-only set | `changes_view() = SetSelection, SetHover, SetCamera, ZoomToFit, SetViewportSize, SetLayerExpanded`; `editor_only` adds `SetTool`; `view_only` adds `Save` | `command.rs:223-240` [V] |
| Acquire | an open gesture → `busy` | `session.rs:420-431` [V] |
| Stop/release | cancels the controller's open gesture, then `SetControl(User)` | `session.rs:475` [V] |
| Renderer | one instanced SDF pipeline; batches split on scissor + atlas page; overlay pass after the scene pass | `scene.rs:103`, `:266`, `:279`, `:284` [V] |
| Instance | `{rect, radii, kind, ellipse, first, count, opacity, stroke, outer, sigma}`; no transform | `stream.rs:16` [V] |
| Shader | vertex places axis-aligned quads; local coordinates are axis-aligned | `scene.wgsl:49`, `:69` [V] |
| Atlas sampler | linear min/mag filtering | `crates/kyanbasu-render/src/atlas.rs:122-123` [V] |
| Export crop | `Region::Node` uses `node().bounds` (geometric world rect) + padding | `offscreen.rs:80-87` [V] |
| Frame target usage | surface config `RENDER_ATTACHMENT` only; offscreen frame target `RENDER_ATTACHMENT \| COPY_SRC`; neither is `TEXTURE_BINDING` | REG `nsh-engine-0.10.0/src/frames.rs:232`, `:771` [V] |
| nsh text field | `input()` with `value`, `multiline`, `caret(bool)`, `selected_range((u32,u32))`, `on_change`, `on_selection_change`, `on_caret_move`, `on_composition_change` | REG `nsh-core-0.10.0/src/element/host.rs:306`, `:893`, `:909`, `:962` [V] |
| nsh cursors | no rotate cursor in `Cursor` | REG `nsh-core-0.10.0/src/effects.rs:1328-1370` [V] |
| parley editing | `editing::Selection::from_point`, `Selection::geometry`, `PlainEditor::set_compose` | REG `parley-0.14.0/src/editing/selection.rs:47`, `:491`; `editing/editor.rs:350` [V] |
| taffy | `taffy 0.16.1` is in both lockfiles via `nsh-core` (features `std, flexbox, grid, block_layout, content_size`) | `cargo tree -i taffy`; REG `nsh-core-0.10.0/Cargo.toml:151-159` [V] |
| TSX gate | `canEdit = () => control().owner === "user"`; menus disable on `!canEdit()` | `src/store/editor.ts:43`, `src/store/menu.ts:36-54` [V] |

---

## 2. Cross-cutting design

### 2.1 Transform model

**Premise check.** M0 is "translation only": every helper (`ancestry`, `Scene::build`, `Target.rect`,
`resized`, `MoveNodes`, export crop) assumes world = sum of offsets. Rotation breaks every one of them, so
M1a must replace the representation, not patch each site.

Options:

| | Mechanism | Strength | Cost / risk | Right when |
|---|---|---|---|---|
| A. `rotation` about the box centre (recommended) | Node keeps `x, y, w, h` (unrotated box, parent-relative) + `rotation°`. `M_local = T(x+w/2, y+h/2)·R(θ)·T(−w/2, −h/2)` | M0 files are exactly `θ = 0`. Editing `rotation` never moves `x, y`. Agents can reason without matrices. Resizing stays in local axes. Rigid transforms compose exactly, so ungroup is lossless. | Inspector "X/Y" means the unrotated box position, not the rotated top-left corner (Figma's convention [U]). No skew or flip. | No skew or flip in M1 (true for the M1 scope) |
| B. Full affine `transform: [a,b,c,d,e,f]` + `w, h` | Figma-like `relativeTransform` | Skew, flip and any composition | Agents must write matrices. Migration rewrites `x, y`. Multi-resize can create skew that the inspector cannot show. Invariants get harder. | Flip and skew are in scope |
| C. Figma-style rotation about the top-left corner | `x, y` = rotated origin | Matches the Figma plugin API [U] | Every rotation edit moves `x, y`. Resizing a rotated node needs trig in every client. | Figma API parity is a goal |

**Decision: A.** Add `flip_x`/`flip_y` later as separate booleans if needed. They compose as scale(−1) in the same
formula, so this design leaves room for them.

Definitions (core, new `transform.rs`):
- `local(n) = Affine::translate(cx, cy) * Affine::rotate(θ.to_radians()) * Affine::translate(−w/2, −h/2)`
  with `(cx, cy) = (x + w/2, y + h/2)`. In y-down coordinates a positive θ is clockwise on screen.
- `world(n) = world(parent) * local(n)`; for roots `world = local`.
- Text AutoWidth/AutoHeight: the box used for the pivot is the *laid-out* size (Scene already overrides
  `rect.width/height`, `snapshot.rs` text branch). The pivot therefore moves when text reflows. This is
  accepted, and Figma behaves the same [U].
- Rotation is normalised on write to `(−180, 180]`, must be finite, and defaults to `0` (serde default).

Snapshot geometry (`Geometry` and `DisplayItem`):
- `transform: Affine` (world, mapping the local box `[0,w]×[0,h]` to world points)
- `size: (w, h)` (laid-out for text)
- `aabb: Rect` (world AABB of the 4 transformed corners). This keeps the meaning of today's `rect` for
  every consumer that wants bounds: `query_nodes.intersects`, `zoom_to_fit`, export crop.
- `clip: Option<ClipId>` (see 2.3) and `clip_aabb: Option<Rect>` (scissor and culling).

`NodeInfo` (agent `get_node`) gains `world_transform: [f64; 6]`, `corners: [Point; 4]` (world, TL TR BR BL of
the local box) and `rotation` (in props). `bounds` stays the world AABB. For θ = 0 everywhere it equals
M0's value, so agent code written for M0 keeps working [U: needs an e2e assertion].

**Selection bounds and handles.**
- Single node, or a group: an oriented box (the node's world transform), 8 resize handles at its local
  positions and 4 rotate zones (below).
- Multi-selection whose members all share the same world rotation (±0.01°): an oriented box in that rotation.
- Otherwise: the world AABB of the members' AABBs (Figma does this [U]).
- `Overlay` changes from `selection_bounds: Option<Rect>` to `selection: Option<OrientedBox{transform, size}>`.
  `handles: Vec<(Handle, Point)>` keep world points, plus `rotate: Vec<(Corner, Point)>`.
- The OUTLINE instance gets the transform (2.4).

**Rotate handles.** No rotate cursor exists in nsh (`effects.rs:1328-1370` [V]). Options: use `Crosshair`, or
`Cursor::Grab` while hovering and `Grabbing` while rotating. Recommend `Grab`/`Grabbing` plus a rotate glyph
drawn by our overlay next to the pointer [U: UX choice].
- Hit zone: a quarter-annulus outside each corner, between 4 and 16 view px from the corner, outside the
  oriented box. Resize handles win inside 5 px (M0 rule, `snapshot.rs:464`).
- `Handle` gains 4 variants `rotate_top_left | rotate_top_right | rotate_bottom_right | rotate_bottom_left`
  (snake_case). This is an additive JSON change in `hit_test` output.
- Drag: `θ' = θ₀ + atan2(p − pivot) − atan2(p₀ − pivot)`. The pivot is the oriented box centre. Shift snaps the
  resulting absolute angle (single) or the delta (multi) to 15°.
- Multi: each top-level member rotates about the pivot. Its centre is rotated, its own `rotation += Δ`, and its new
  `x, y` comes from the rotated centre in parent space. Parent space can itself be rotated, so convert with
  `world(parent).inverse()`.

**Resize of a rotated node.** Project the pointer delta into the node's local axes
(`world(n).inverse()` linear part), apply M0's `resized()` in local space (`tools.rs:492`), then solve
`x, y` so that the anchor (the opposite handle, or the centre with Alt) stays fixed in parent space:
`anchor_parent = local'(anchor_local')`.

**Multi-selection resize with rotated members (policy).** A non-uniform scale of a rotated member needs skew,
which option A cannot represent. Policy:
- Uniform scale (Shift, or sx == sy) is exact: scale centres about the anchor and scale sizes.
- If a member's rotation relative to the selection box is a multiple of 90°, the scale is exact (swap sx/sy at
  90°/270°).
- Otherwise it is approximate. Member centres follow the affine scale exactly. Member sizes scale by the box
  scale projected onto the member axes (`w' = w·hypot(sx·cosφ, sy·sinφ)`, `h' = h·hypot(sx·sinφ, sy·cosφ)`, where
  φ is the member angle relative to the box). Rotation is unchanged. The result is no skew, but the members no
  longer exactly fill the scaled box.
- Document this in agent-api.md. Test: uniform exact; 90° exact; 30° within the stated formula.

**Reparent with rotation.** `MoveNodes{preserve_world: true}` computes
`local' = world(new_parent).inverse() * world(n)`. This is a rigid transform because every factor is
rotation + translation, so `θ' = θ_world(n) − θ_world(new_parent)`. `x', y'` comes from the centre:
`c' = world(new_parent).inverse() * world_center(n)`, `x' = c'.x − w/2`. Exact up to float error.
Test: a round trip through a rotated frame returns the original world corners within 1e-9.

**Export bounds.** `Region::Node` keeps using `bounds`, which is now the rotated AABB (`offscreen.rs:80-87`).
The PNG is axis-aligned and contains the whole rotated node. M1c adds `visual_bounds` (outer stroke,
shadow extent `|offset| + 3σ + spread`, blur `3σ`) and switches export to it. M0 already clips shadows at the
export edge: this is a **pre-existing** gap, and I have not verified it with a pixel test [U].

### 2.2 Containers and the normalisation pass

**Premise check.** "Only frames own children" is hard-coded in `NodeKind::children()` (`model.rs:167`),
file import (`file.rs:125`) and `target()` (`document.rs:104`). M1 needs four container kinds. Generalise
once in M1a:

```rust
impl NodeKind {
    pub fn children(&self) -> &[NodeId];           // Frame | Group | (M1b) Boolean
    pub fn children_mut(&mut self) -> Option<&mut Vec<NodeId>>;
    pub fn accepts_child(&self, child: &NodeKind) -> bool; // Frame: any; Group: any; Boolean (M1b): shapes, paths, groups, booleans
}
```

`target()` → `accepts_child`. Import accepts `children` on any container. `siblings()` uses `children_mut`.

**Every site that matches `NodeKind::Frame` literally and must move to the container API [V `grep -rn "NodeKind::Frame"`]:**
- `document.rs:106` (`target`)
- `document.rs:119` (`siblings`)
- `document.rs:166` (`duplicate`: otherwise a duplicated group loses its children)
- `file.rs:51` (`nested`, save: otherwise saving drops group children)
- `file.rs:122` (`import`)
- `snapshot.rs:221` (`Scene::build` recursion: otherwise group children are never drawn or hit)
- `session.rs:258` (`SetLayerExpanded` requires a frame: groups must expand in Layers)

These stay frame-only, by design:
- `snapshot.rs:456` (`frame_at`: drawing tools create inside frames, not groups)
- `model.rs:332` (`clip_content`)
- `model.rs:403` (`corner_radius` allowed)

**Normalisation pass (new, M1a).** `Document::normalize(&mut self, dirty: &BTreeSet<NodeId>, rev, measure: &mut dyn Measure)`
runs inside `apply_locked_prepared`.

*When it runs.* A naive "after every command" schedule breaks gestures. `Drag::update` builds every
`update_node` from parent-space values frozen at press time (`tools.rs:399`, `:461-462`) and emits all of them for one
pointer move up front. A group fit between them would re-base the children and make the remaining and later
patches stale. So:
- (a) Normalise at the **end of each batch** when no gesture is open after the batch.
- (b) Normalise at `CommitGesture`, before the gesture's `Entry` is computed, so the fit joins the gesture's undo entry.
- (c) Never normalise while a gesture is open.

This is safe because a group's stored box only affects its children's world transform through
`T(x+w/2, y+h/2)·R·T(−w/2, −h/2)`, and fit changes the box, the group position and the children together so that
world positions are invariant. A stale box is a looser box, never a wrong world position.

*World queries never read a group's stored box.* Commands that need group geometry inside a batch (`align_nodes`,
`rotate_nodes` pivot, marquee, the selection overlay) use a derived `world_aabb(id)` (the union of the descendants'
oriented boxes), so the result does not depend on whether fit has run yet. The stored box matters only as the
group's local frame. Group resize lowers to scaling the group's descendants (multi-resize policy, §2.1), frozen in
world space at press; nested groups fit at commit.

*Text measurement (pass 0).* Auto-sized text has two boxes today. `Scene::build` substitutes the laid-out
`width/height` for AutoWidth/AutoHeight text (the `snapshot.rs` text branch), but `Document::apply` only sees the
stored box (e.g. 100×20 from `tools.rs:542` `create`). Rotation pivots, align, group fit and rotation-aware reparent
all need the real centre.
- Decision: pass 0 writes laid-out sizes into AutoWidth/AutoHeight text nodes through a `Measure` trait that Session
  implements with its `TextService` (the same layout cache the scene uses). From then on the stored box equals the
  drawn box, and the scene substitution becomes a debug assertion.
- On `open`, pass 0 runs once as part of loading. Font differences between machines can change sizes, so the loaded
  document is not marked dirty: the saved token is set after loading.
- M1d auto layout reuses the same `Measure`.

*Passes, in order.*
- Input `dirty`: the ids the batch (or gesture) touched plus their ancestors. The changed set is computed by
  pointer diff against the batch start (or the gesture start), as in `history.rs::changed`.
- Passes, bottom-up per affected chain:
  0. (M1a) text measure
  1. (M1d) auto layout
  2. (M1a) group fit
  3. (M1b) boolean box fit
  4. (M1d) instance sync
- Each pass writes nodes through `edit()`, so `changed()` and the undo `Entry` pick its changes up without new
  history code.
- Invariant: `normalize` is idempotent. Test: normalising a normalised document returns `Arc::ptr_eq` for every node.

**Undo coverage (constraint from `history.rs:15-20`).** Every M1 document fact lives in **nodes**:
groups, booleans, paths, component definitions (a frame flag), instances and overrides. There are no new
document-level tables, so `Entry` needs no extension. One exception: image *pixels* live in an immutable
content-addressed blob store (2.9). Undo restores node references, which are just hashes. The blob store
only grows during a session and is pruned on save from the union of the document and the undo/redo stacks.
If the council prefers document-level tables, `Entry` must gain `tables: Option<[Arc<Tables>;2]>` and `changed_ids`
must report them. I recommend against that.

### 2.3 Clipping with rotation (rotated frames, nested clips)

Today the clip is an axis-aligned `Rect` intersected down the tree (`snapshot.rs:227`) and drawn as a scissor
(`scene.rs:279`). A rotated frame cannot clip with a scissor. Options:

| | Mechanism | Strength | Cost / risk | Right when |
|---|---|---|---|---|
| A. Analytic clip chain (recommended) | Core emits `clips: Vec<Clip{inv: Affine (world→clip local), size, radii, parent: Option<u32>}>`. The instance carries `clip: u32`. The fragment shader walks the chain (depth is usually ≤ 3) and multiplies coverage by each clip's SDF coverage. The scissor = clip AABB, used only for culling. | One pass. Exact AA on rotated and rounded clips. Frames' rounded corners finally clip (M0 clips to the square rect [V: scissor only]). Hit-test uses the same chain. | Per-fragment cost grows with nesting depth. Batches still split on scissor change, but scissor = clip AABB, which changes no more often than today. | Clip depth is modest (design docs) |
| B. Stencil clip | depth-stencil attachment; increment on frame shape, test equal | Arbitrary clip shapes (paths) | Second pipeline variant per clip state. Aliased edges without MSAA. Extra pass state. | Clipping by arbitrary vector masks (not in M1) |
| C. Offscreen layer per clipping frame | render children to a texture, composite with the frame mask | General (pairs with effects) | Memory and passes per frame. Slow for many frames. | Only for frames that already need a layer (M1c effects) |

**Decision: A in M1a.** M1c uses C only where a layer already exists.
- Core `hit()` checks `clip_chain_contains(p)` instead of `clip.contains(p)`.
- `frame_at()` checks the oriented box.
- Overlay handle visibility checks the chain.
- `bounds(None)` (zoom-to-fit) uses `aabb ∩ clip_aabb`, the same semantics as today.
- This is a visible change: rounded frames now clip their children's corners. Mention it in the M1a changelog.

### 2.4 Render pass structure

**M1a (transform + clip chain, still 2 passes).**
- `Instance` gains `xform: [f32; 6]`: the world affine of the local box, row-major `a b c d e f`, in points.
  It also gains `clip: u32`, with 0 meaning none (index into a new `clips` storage buffer).
  `rect` becomes local `(0, 0, w, h)`.
- The vertex shader computes `world = xform * (local corner ± margin)`, then `pixel = world·zoom·scale +
  translation`. The local coordinate stays interpolated, so `roundedBox`/`ellipse` SDFs and gradients are
  unchanged.
- `fwidth(d)` remains correct under rotation because derivatives are taken in screen space [U: verify with a
  45° AA-edge pixel test].
- Shadows: the analytic box shadow (`scene.wgsl` `boxShadow`) is evaluated in local space. Shadow offset
  `(x, y)` is in **local** space: it rotates with the node, as CSS `box-shadow` does under `transform` [U whether
  Figma does the same; make it a documented choice].
- Glyph quads: GLYPH instances get the text node's xform. When `xform` is a pure translation, keep the current
  pixel snapping (`scene.wgsl:165` branch). When rotated, sample the axis-aligned mask bilinearly. The sampler
  is already linear (`atlas.rs:122-123` [V]). Rotated text is slightly soft. Rasterising with a swash transform
  per angle bucket would be exact, but it multiplies atlas pressure, so defer it [U: judge visually].
- OUTLINE/HANDLE overlay instances take the selection's oriented transform. Handles stay screen-aligned squares
  (or rotate with the box [U UX]).

**M1b (mask instances).** Add a new `MASK` instance kind: an atlas-sampled coverage × a brush evaluated in node-local
space via `xform⁻¹`. Masks come from zeno (2.6, §3.2). Same stream, same z-order, same batching rules as glyphs
(page changes split batches).

**M1c (layer graph).**
- Compile the display list into ops:
  `Draw(range) | PushLayer{id, device_bounds, opacity, effects} | PopLayer | Backdrop{shape, radius}`.
- Render the scene into an **intermediate canvas texture** (`RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_SRC`)
  whenever any layer or backdrop op exists. The frame target is not sampleable (`frames.rs:232`, `:771` [V]).
  Blit to `frame.target()` at the end. With no layers, keep today's direct path.
- Layers come from a texture pool keyed by power-of-two size buckets and freed by frame generation.
- Blur: downsample by 2 until σ ≤ 4 px, run a separable 9-tap Gaussian, then upsample bilinearly. σ = radius / 2,
  consistent with M0's shadow (`stream.rs` sets `sigma = blur * 0.5`).
- Overlay pass last, unchanged.

### 2.5 File format versioning and M0 migration

- `pub const CURRENT_VERSION: u32` in `file.rs`; `Document::default().version = CURRENT_VERSION`.
- `Document::validate` requires `version == CURRENT_VERSION` (`document.rs:21`); in memory the document is always current.
- `Document::open`: parse to `Value`, read `version`.
  - Reject `> CURRENT_VERSION` with `Validation{path:"version"}`, message "saved by a newer Kyanbasu".
  - Run `migrate(value, from)`, a chain of pure `fn vN_to_vN1(&mut Value) -> ResultOf<()>`.
  - Then deserialise as today (`file.rs:89` replaced).
- v1→v2 (M1a): structural no-op. `rotation` defaults to 0 and groups are new. The step exists anyway, so the chain
  is exercised from day one, and it rewrites `version`.
- Later steps: v2→v3 (M1b: stroke `dash`/`cap`/`join` defaults, no rewrite); v3→v4 (M1c: image store layout);
  v4→v5 (M1d: layout defaults).
- Save always writes `CURRENT_VERSION`. Saving an opened M0 file upgrades it in place. The atomic temp+rename
  behaviour is unchanged.
- Fixture: generate `crates/kyanbasu-core/tests/fixtures/m0-v1.kyan` **with the current M0 code before any schema
  change**. Include a frame with `clip_content`, a gradient rounded rect with a shadow, an ellipse, CJK text,
  a locked hidden node and `retired` ids. Commit it.
- Test: open → node-by-node equality with the expected values (rotation 0), save → `version: 2` → reopen → `==`.

### 2.6 Path geometry library split

- **Core:** `kurbo 0.13.2`: `BezPath`, `Affine`, `Shape::contains`/`winding` (fill hit-test), `bounding_box`,
  `nearest`/segment distance (stroke hit-test), dashing and stroke expansion for hit-testing dashed or thick
  strokes, SVG `d` import/export.
- **Render:** `zeno 0.3.3` (already a transitive dependency of swash): fill and stroke masks with dashes, caps
  and joins, transform, nonzero/evenodd.

Core converts the document path to `BezPath` and caches it per `(node rev, size)`. The renderer receives the
`BezPath` or an equivalent verb/point list in the snapshot, so it does not re-parse.

### 2.7 Text editing state vs exclusive control

The edit session is a **gesture** labelled "Edit text", owned by the origin that opened it. The gesture-owner check is
`g.origin == origin` (`session.rs:626` block), and `Origin::Ui` ≠ `Origin::Input`. So the canvas double-click that opens
the edit (`Origin::Input`, via the tool machine) and the hidden field's `edit_text`/`set_text_selection`/`set_composition`
dispatches must use the **same origin**. Decision: the native canvas component owns the hidden field and dispatches as
`Origin::Input`. The inspector content field (`Origin::Ui`) stays a separate, commit-on-blur edit that is refused with
`busy` while an inline edit is open.
- Keystrokes dispatch `edit_text` (document command) inside the gesture, so they apply live, publish and
  collapse into one undo entry on commit.
- Editor state `text_edit: Option<TextEdit{node, anchor, caret, composition: Option<Composition{text, cursor}>}>`
  holds what is not document state.

| Event | Behaviour |
|---|---|
| Agent `acquire` while the **user** has an idle text edit (no composition) | `acquire` first commits the user's text gesture (one undo entry "Edit text", origin Ui), closes `text_edit`, then grants control, all in one publication. This is new: today `acquire` returns `busy` for any gesture (`session.rs:430-431`). Rationale: a text edit lasts minutes, a drag lasts seconds. Without this, a caret left in a text box would lock agents out indefinitely. |
| `acquire` while an IME composition is active | `busy{gesture_label:"Edit text"}` (composition lasts seconds; committing it would lose marked text) |
| User presses Stop while the agent owns a text edit (via `simulate_input`) | M0 rule: Stop cancels the agent's unfinished gesture (`session.rs:475`). The text reverts to the pre-edit content. Already-committed edits stay undoable. |
| Control change | `SetControl` resets `input` (`session.rs` `Command::SetControl` arm) and also clears `text_edit`. The native side sees `text_edit == None` and unmounts or blurs the hidden input, which ends any OS composition [U: nsh blur aborts marked text]. |
| Viewer (user while an agent controls) | Double-click on text lowers to click selection (`lower_view`); no edit session. The hidden input is never mounted while `canEdit()` is false. |
| Undo while editing | Cmd+Z inside the field goes to the field (nsh `text_edit::Model` undo; REG `text_edit.rs:259-274` [V]). The resulting `on_change` dispatches `edit_text` inside the gesture. Document undo is available after commit. |

### 2.8 Selection semantics with groups

- A click hits the deepest item, then promotes the hit to the **outermost group ancestor that is not "entered"**.
  A group is entered when the selection contains it or any of its descendants.
- A double-click (clicks == 2 on PointerDown, `tools.rs:184`) enters one level.
- Cmd+click selects the deepest item.
- Frames are not promoted (M0 behaviour preserved).
- `hit_test` (agent) gains `deep: bool` (default false = the same promotion as the mouse).

### 2.9 Image storage (user decides)

The blob store is identical in every option: `sha256` (hex) → original bytes plus decoded premultiplied RGBA8, kept in an
`ImageStore` shared with the renderer the way `FontRegistry` is. Nodes reference `"sha256:<hex>"` from `Paint::Image`.

| | Format | Strengths | Costs | Right when |
|---|---|---|---|---|
| A. Embedded base64 in the `.kyan` JSON | `"images": {"sha256:…": {"mime":"image/png","data":"…"}}` at document level | Single plain file, the current save path (temp + rename), trivial migration, no new crates (`base64 0.23.1` already in kyanbasu-agent [V]) | +33 % size. Every save re-encodes every image. JSON parse time grows with image bytes. Git diffs become noise. | Few small images (icons) |
| B. macOS document package (recommended) | `Name.kyan/` directory: `document.json` + `images/<sha256>.<ext>`. Info.plist declares the UTI as `com.apple.package` so Finder shows one file [U: how apple-ship/nsh generate document types]. | Content-addressed blobs are immutable, so a save writes only new blobs plus the JSON (temp + rename of `document.json`). Git-diffable JSON. Fast open: images decode lazily. | First save of an M0 single-file `.kyan` must convert a file into a directory. Not atomic: write `Name.kyan.tmp/`, rename old file → `.bak`, rename dir → `Name.kyan`, delete `.bak`; recovery on next open. Sharing outside macOS shows a folder. Blob GC on save. | Real design work with photos (the expected case) |
| C. Zip container | `.kyan` = zip(`document.json`, `images/…`) | Single file everywhere. Atomic temp + rename. | New crate (`zip` is not locked [V]). Whole-archive rewrite per save. Not diffable. | Files are shared often outside macOS |
| D. Sidecar folder | `Name.kyan` + `Name.kyan-assets/` | Simple | Breaks on move/rename. Two things to copy. | Never recommended |

**Recommendation: B**, with automatic promotion. A document with no images may still be saved as a plain file,
so M0 files stay files until the first image is added; a document with images saves as a package.
- The cost of B is two on-disk shapes. If the user wants one shape, choose "B always" (every save becomes a
  package, M0 files are converted on first save) or A.
- Agents never touch the file format: they import through MCP (§3.6), so the choice affects only Save/Open and git.
- **Ask the user before M1c.**

### 2.10 Performance budgets (release build, M-series Mac) [U: all are targets, except the measured probe numbers]

| Path | Budget | Notes |
|---|---|---|
| Scene rebuild (10k nodes, no text change) | ≤ 2 ms | existing M0 budget (`architecture.md` §2.7); the transform adds one affine multiply per node |
| `normalize` per command | ≤ 0.5 ms typical, ≤ 2 ms for a 1k-child auto layout | dirty-chain only |
| Hit-test (10k) | ≤ 1 ms | inverse transform per candidate; AABB reject first |
| Marquee update | ≤ 2 ms per pointer move at 10k | AABB filter, then OBB SAT |
| Boolean recompute (2 operands, ~20 curves) | ≤ 0.2 ms | measured: linesweeper union 0.07–0.10 ms, subtract 0.07 ms [V probe] |
| Boolean n-ary (40 circles) | ≤ 5 ms | measured: linesweeper single sweep 1.8–3.9 ms [V probe]; cached by subtree rev |
| Path mask raster (≈160×106 px) | ≤ 0.3 ms | measured: zeno 0.03–0.22 ms [V probe] |
| Mask atlas upload per frame | ≤ 4 MB | tile masks > 1024 px; reuse the nearest bucket during zoom |
| Layer blur (1080p layer, radius 32) | ≤ 2 ms GPU | downsample chain |
| Keystroke → glyphs on screen (inline edit, 1k chars) | ≤ 16 ms | parley relayout of one node + snapshot |
| Image decode 12 MP JPEG | off the lock, ≤ 250 ms | `prepare_image` outside the mutex (N7 pattern) |

---

## 3. Features

Each feature lists schema, commands and the gate, undo, rendering, interaction, MCP, tests and risks.
**Gate rule [V `session.rs:530`, `command.rs:223-240`]:** the gate denies by default. Any new command that is
*not* added to `changes_view()`/`editor_only()` is automatically (a) refused for the user while an agent
controls (`agent_working`), (b) refused for an agent without control (`not_in_control`/`stopped_by_user`), and
(c) applied only inside the locked transaction. I list every proposed addition to those sets explicitly; every
other new command needs no gate code.

### 3.1 M1a: rotation + marquee/multi-selection/align/distribute/group (implementation-grade)

#### Schema v2 (exact)

```rust
// model.rs: NodeInit, appended
#[serde(default)] pub rotation: f64,          // degrees, clockwise (y-down), about the box centre; normalised to (-180, 180]
// NodePatch
#[serde(skip_serializing_if = "Option::is_none")] pub rotation: Option<f64>,
// NodeKind, new variant
Group { #[serde(default)] children: Vec<NodeId> },
// Kind, new variant
Group,
```

Validation (`NodeInit::validate`, `model.rs:387`):
- `rotation.is_finite()`, then normalise on write in `patch()` and `CreateNode`.
- Group: `fills.is_empty() && stroke.is_none() && shadow.is_none() && corner_radius == [0;4]`; returns
  `Validation{path:"group"}`. `opacity`, `visible`, `locked` and `rotation` are allowed.
- A non-empty group is normally kept consistent by `normalize`. An empty group is deleted by `normalize`
  (Figma does this [U]) and its id retired. That is why `create_node{kind:"group"}` with no children is
  rejected (`Validation{path:"children"}`): agents must use `group_nodes`.
- File: `children` is allowed on groups (`file.rs:125` generalised).
- `Document.version = 2`; migration step v1→v2.

Group fit (normalisation pass 2):
- Let `U` be the union of the children's oriented boxes, mapped into the group's local axes. Use the group's
  current rotation: transform each child's 4 corners by `local(child)`, take min/max.
- If `U ≠ [0,w]×[0,h]`, shift every child by `−U.min` (local translation), set `w, h = U.size`, and move the
  group so world positions do not change. The new group centre is `local(group)·(U.center)` in parent space,
  so `x = c.x − w/2, y = c.y − h/2`. Rotation is unchanged.
- Nested groups fit bottom-up.
- Test: random rigid children → after fit, every child's world corners are unchanged within 1e-9, and the group box
  equals the tight union.

#### Commands (all document commands → undoable; gate: default deny, no additions to view sets)

| Command | Semantics | Errors |
|---|---|---|
| `update_node{id, patch:{rotation}}` | rotate about its own centre (x, y unchanged) | `Locked` (incl. ancestors), `Validation{rotation}` |
| `rotate_nodes{ids, by, pivot?: {x, y} (world)}` | `top_level(ids)` (`document.rs:128`); each member rotates by `by` degrees about `pivot` (default: centre of the members' world AABB union) | `NotFound`, `Locked`, `Validation{by}` |
| `group_nodes{ids, id?, name?}` | `top_level(ids)`. The group is created in the parent of the **frontmost** member (painter order), at that member's index. Members move into it with `preserve_world` (rotation-aware, §2.1) and keep their relative z-order; then `normalize` fits. The created id is reported in `created_ids`. Group rotation = 0. | `Validation{ids}` if empty, `Locked`, `DuplicateId`, `InvalidParent` (the target parent cannot accept, e.g. a future boolean rule) |
| `ungroup_nodes{ids}` | each must be a group. Children move to the group's parent at the group's index, keep z-order, compose `local(group)∘local(child)` exactly (rigid), inherit the group's opacity by multiplication (Figma does this [U]) and visibility (hidden group → hidden children). The group id is retired. `changed_ids` lists the children; selection becomes the children (the TSX/menu batch adds `set_selection`). | `Validation{ids: expected groups}`, `Locked` |
| `align_nodes{ids, align: left\|center\|right\|top\|middle\|bottom, to?: selection\|parent}` | Default `to`: `selection` with ≥ 2 top-level members, `parent` with 1. Uses world AABBs. The world delta along one axis is converted into each member's parent space through `world(parent).inverse()` (linear part only). A rotated parent makes the move diagonal in local space, which is correct. | `Validation{to}` when `parent` is requested for a root node |
| `distribute_nodes{ids, axis: horizontal\|vertical, spacing?}` | ≥ 3 members (≥ 2 with `spacing`). Sort by AABB min on the axis. Without `spacing`, the first and last stay put and the gaps equalise. With `spacing`, nodes pack from the first. | `Validation{ids}` |

Not new commands:
- Marquee is input only. Agents use `set_selection` or `simulate_input`.
- Select all (Cmd+A) is lowered by the tool machine/menu to `set_selection{ids}`, where ids are the siblings of
  the current selection's first member, or the roots when nothing is selected.
- `move_nodes{preserve_world}` becomes rotation-aware (§2.1). This is a behaviour change only for rotated
  parents, which do not exist in v1 files.

#### Tool machine (`tools.rs`)

- `Action::Rotate{targets: Vec<RotTarget{id, center_world, rotation, size}>, pivot: Point, start_angle: f64}`.
  Opens gesture "Rotate"; one undo entry. Emits `update_node{x, y, rotation}` per member.
- `Action::Marquee{start: Point (world), base: Vec<NodeId>, additive: bool}`.
  - Starts when a Select-tool press misses everything, or lands on the body of an **unselected root frame
    that has children** and is then dragged ≥ 2 px [U UX: Figma-like. A click without drag still selects the
    frame, so frames remain movable by dragging once selected or by a press on their name label (future)].
  - **It opens a gesture "Select", exactly as Pan opens "Pan"**, even though it changes no document state.
    The drag lifecycle depends on that:
    - `PointerUp` pushes `CommitGesture` unconditionally (`tools.rs:207`);
    - lost pointer-up recovery only runs inside `if let Some(g) = &draft.state.gesture` (`session.rs:626`);
    - `PointerDown` asserts `!dragging()` (`tools.rs:187`);
    - Escape and `PointerCancel` drop drags through `CancelGesture`.

    The cost: `acquire` returns `busy{gesture_label:"Select"}` for the seconds a marquee lasts. This is the same
    trade-off as Pan and as an IME composition (§2.7). Cancel restores the selection that existed at press
    (`base`, kept in the action; the selection is not part of document undo).
  - Each move emits `set_selection{ids: base ∪ hits, mode: replace}`. Overlay `marquee: Option<Rect>` draws a
    1-px outline and a 10 % blue fill.
  - Hits: candidates are the root nodes. A root frame is a candidate itself only when the marquee fully contains its
    AABB; otherwise its direct children are candidates. Hidden and locked nodes are excluded.
  - Intersection: marquee AABB vs member OBB by SAT (4 axes). Ellipse and text use the box in M1a.
  - Shift = additive, with base = the current selection.
- `Action::Transform` keeps handling move and resize. `Target` stores `local: (x, y, rotation)` and `world: Affine`.
  The resize math is §2.1. Single-node resize happens in local axes.
- Viewer: **no marquee for the viewer in M1a.** `lower_view` keeps click-select. The reason: `InputState` is singular
  and owned by the controller (`tools.rs` `InputState`; reset on control change). A viewer marquee would need a
  second, viewer-owned drag slot that is never cleared by the controller's input. Record it as a follow-up.
- Keys (`shortcut`, `tools.rs:258`):
  - Add Cmd+A, Cmd+G, Shift+Cmd+G and Alt+A/D/W/S/H/V (align left/right/top/bottom/h-centre/v-centre, Figma
    bindings [U]), Alt+Shift+H/V (distribute), and `[`/`]` rotation by ±15°? (optional) as canvas shortcuts.
  - The modifier filter at `tools.rs:236` must allow these combinations.
  - The same actions also go into the TSX menu (Arrange) so they work without canvas focus.
- Group hit promotion (§2.8) in `Scene::hit`.

#### UI entry points (TSX)

- Inspector (`src/panels/Inspector.tsx`): a rotation field (degrees; scrub = gesture "Rotate", like opacity), an
  align row (6 buttons, 2 distribute buttons) enabled for ≥ 2 or ≥ 3 selected, and a Group/Ungroup button.
  Everything is disabled on `!canEdit()` (`src/store/editor.ts:43`).
- Menu (`src/store/menu.ts`): an Arrange menu with Group (cmd+g), Ungroup (cmd+shift+g), Align ×6, Distribute ×2 and
  Rotate 90° CW/CCW, each `disabled: !canEdit() || selection too small`.
- Layers (`src/panels/Layers.tsx`): a group icon (Kind `group`), expandable, and multi-select with Shift (toggle) and
  Cmd (add) [U: current Layers selection modes].
- Canvas: rotate zones, marquee, group promotion and double-click enter.

#### Rendering (M1a)

- §2.4 M1a: `xform` + `clip` per instance, a clip-chain storage buffer, and an oriented OUTLINE.
- The marquee overlay instance is a new `MARQUEE` kind (fill + outline).
- Groups draw nothing themselves.

#### MCP / CLI

- No new tools. The new commands appear in the `dispatch` input schema via schemars.
- `get_node` and `query_nodes` return `rotation`, `world_transform` and `corners`; `kind: "group"`.
- `hit_test` returns the rotate handles; add `deep` (§2.8).
- The CLI reaches everything through `--cli dispatch` [U: confirm the CLI subcommand forms in `kyanbasu-agent/src/client.rs`].
- `docs/agent-api.md`:
  - the transform definition, with a worked example
  - the multi-resize approximation policy
  - group fit semantics
  - align/distribute semantics
  - error kinds
  - a "rotated card" example batch

#### Tests (M1a)

- **Core engine** (`crates/kyanbasu-core/tests/engine.rs`):
  1. M0 fixture opens; round trip writes v2; reopen equals.
  2. A file with `version: 3` is rejected; `rotation: NaN`/`"inf"` is rejected.
  3. `update_node rotation 450` stores `90`.
  4. World corners of a rotated child inside a rotated frame match the closed form.
  5. `move_nodes preserve_world` round trip through rotated parents is exact to 1e-9.
  6. `group_nodes` + `ungroup_nodes` preserve world corners of every member (proptest over random rigid
     transforms); undo/redo restores ptr-equal documents.
  7. Group fit is idempotent (`Arc::ptr_eq` after a second `normalize`); an empty group is deleted in the same
     transaction and is undoable.
  8. Align/distribute on rotated members uses AABBs; a rotated parent gets a diagonal local delta.
  9. Gate: every new command from the user while an agent controls → `agent_working`; from an agent without
     control → `not_in_control`; after Stop → `stopped_by_user`.
  10. The undo proptest (`engine.rs:181`) extended with rotate, group, ungroup, align, move/reparent, duplicate
      and gesture cancel. This also closes the M0 coverage gap noted in `architecture.md` §7.
- **Core input** (`tests/input.rs`):
  1. Rotate-zone hover → handle; drag with Shift snaps to 15°; a single undo entry "Rotate".
  2. Resizing a 30°-rotated rect keeps the opposite corner fixed in parent space.
  3. A marquee from empty canvas selects intersecting rotated nodes (an OBB that misses while its AABB hits →
     not selected); Shift-marquee adds; a marquee opens gesture "Select" and leaves no undo entry; `acquire`
     during a marquee → `busy`; Escape restores the press-time selection; a lost pointer-up followed by a new
     press cancels the marquee and starts fresh.
  4. A drag of a child inside a group: the group box stays stale during the gesture and fits at commit. The
     undo entry contains the child, the siblings and the group. World corners of the siblings are unchanged.
  5. `group_nodes` then `align_nodes` on the new group in **one batch** gives the same result as two batches.
     This proves that world queries use the derived group bounds.
  6. AutoWidth text: after `create_node`, the stored width equals the laid-out width (pass 0). `rotate_nodes`
     pivots on the laid-out centre.
  7. Click in a group selects the group; double-click selects the child; Cmd+click selects the deepest node.
  8. Hit-test honours a rotated, rounded clip (a point in the square corner outside the radius → miss).
  9. Viewer press during agent control = click-select only.
- **Render** (`crates/kyanbasu-render/src/offscreen/tests.rs`):
  1. A 45° rect: interior colour exact; AA edge 0 < a < 255 along the diagonal; corner pixels transparent.
  2. A rotated frame clips a child (pixel outside the rotated frame transparent).
  3. A rounded frame clips the child at its corner.
  4. Rotated text has ink inside its rotated layout box.
  5. A rotated shadow is offset in local space.
  6. Bgra and Rgba at scales 1, 2 and 1.6 (M0 matrix).
- **Agent e2e** (`crates/kyanbasu-agent/tests/e2e.rs`): dispatch a rotated card plus `group_nodes`/`align_nodes`;
  `get_node` corners; `export_png` of a rotated node has the AABB size; `tools/list` schema contains the new commands.
- **`nsh test`** (`App.test.tsx`): press Group/Ungroup/Align buttons and menu items; type a rotation; buttons are
  disabled while an agent controls.

#### Risks (M1a)

| Risk | Mitigation |
|---|---|
| Hidden translation-only assumptions remain (`ancestry`, `frame_at`, `create()` origin `tools.rs:542`, overlay handle clip test) | grep every `.x +`/`rect.x` site in core; route all world math through `transform.rs`; the proptest compares against kurbo |
| Clip chain cost in deep trees | cap the chain walk at 8 and fall back to the AABB scissor beyond [U] |
| Marquee-on-frame-body UX surprises M0 users | keep the M0 move-on-drag for **selected** frames; note it in release notes; council/user may veto |
| Rotated glyph softness | accepted for M1a; transform-aware rasterisation is a later option |

### 3.2 M1b: vector paths, pen tool, dashed strokes, boolean ops

**Schema v3.**
- `NodeKind::Path{ subpaths: Vec<SubPath{ points: Vec<Anchor{x, y, in_: Option<[f64;2]>, out: Option<[f64;2]>}>, closed: bool }>, fill_rule: nonzero|evenodd }`.
  Anchors are in node-local points with handles relative to their anchor. JSON names: `in`/`out`.
- Inputs also accept `svg: "M…"` on create and patch, parsed with `kurbo::BezPath::from_svg`
  (normalised to anchors; quads elevated to cubics). `get_node` adds a computed `svg` string for agents.
- Box: the path's control-free bounds; normalisation pass 3 refits the box to the anchors (like group fit, with
  rotation preserved). Resizing the box scales the anchors.
- `Stroke` gains `dash: Vec<f32>` (even count after normalisation, empty = solid), `dash_offset: f32`,
  `cap: butt|round|square`, `join: miter|round|bevel`, `miter_limit: f32 (4)`. Serde defaults keep v2 strokes identical.
- `NodeKind::Boolean{ op: union|subtract|intersect|exclude, children }`: a **live** container.
  - Accepted children: Rectangle, Ellipse, Path, Group, Boolean (and Text in a later step).
  - The boolean node's own fills and stroke are used; operand paints are ignored. That is Figma's rule [U].

Options (booleans):

| | Mechanism | Evidence | Right when |
|---|---|---|---|
| linesweeper 0.5.0 (recommended) | kurbo-native sweep; keeps cubic output; n-ary via `Topology::<i32>::from_path` | union rel. err 8.1e-6 (11 curve segments), subtract 5.8e-6; identical/edge-sharing/tangent cases correct; 40-circle single sweep 1.8–3.9 ms [V probe] | curve-preserving booleans (design-tool quality) |
| i_overlay 9.3.0 (fallback) | integer-robust polygon overlay on flattened input | union rel. err 9.1e-4 with 111 points (**curves lost**); 40 circles 0.33–0.95 ms; tangent case gives 2 shapes (correct) [V probe] | strict lock policy forbids feature changes on existing crates, or extreme robustness needs |
| flo_curves 0.8.1 (rejected) | bezier path arithmetic | correct areas incl. tangent case after per-path measurement (first run's `0.0` was my signed-sum artifact) [V probe]; returns oppositely oriented paths for disjoint output; older API | none |

- **Boolean geometry** is computed in core during `Scene::build`, cached by `(node id, hash of operand revs and sizes)`
  in the `Scene` and carried as `Arc<BezPath>` in `DisplayItem`.
- `flatten_nodes{ids}` bakes a boolean (or any shape) into a Path node, preserving its world transform.

**Rendering.** Options:

| | Mechanism | Strength | Cost | Right when |
|---|---|---|---|---|
| A. zeno CPU coverage masks → R8 mask atlas (recommended) | Rasterise at device resolution with the full linear transform (rotation × zoom × scale); bucket scale like glyphs; quantise subpixel translation to 1/4 px; tile masks larger than 1024² and only rasterise visible tiles (viewport + margin) | Exact analytic AA, the same quality as glyphs. Reuses atlas/etagere/LRU/zoom-bucket reuse (`ZoomActivity`). No MSAA. No new crates. Dashes, joins and caps come from zeno [V probe: dashed/solid coverage 0.675 vs 0.667 expected]. | CPU raster on zoom change; atlas pressure at high zoom on huge paths (mitigated by tiling) | Typical design documents (hundreds of paths) |
| B. lyon_tessellation 1.0.23 + 4× MSAA | Triangles in local space, re-tessellated per tolerance bucket; MSAA scene pass with resolve | Resolution-independent pans; GPU fill-rate only | Changes the whole scene pass to MSAA (memory ×4). Analytic SDF shapes keep their own AA. Coarser edge AA (5 levels). Dashes need lyon stroke + our own dashing. Adds 3–4 crates [V: lyon_geom 1.0.20, lyon_path 1.0.19, float_next_after 1.0.0 in the probe lock]. | Very large or many paths, where CPU raster is too slow |
| C. GPU analytic coverage (sparse strips / compute) | vello-style | Best scaling | Large new subsystem; rejected for M0 for the same reasons | Not M1 |

**Decision: A.**
- Rect/ellipse with a dashed stroke render the stroke through the mask path. The fill stays on the SDF path.

**Pen tool.**
- `Tool::Pen` (key P). Click adds an anchor; drag pulls symmetric handles; Alt-drag breaks symmetry; clicking
  the first anchor closes; Enter/Escape finishes.
- Each anchor addition is **its own dispatch and undo entry** ("Add point"). A whole pen session would be one
  gesture spanning minutes and would block `acquire` (same reasoning as §2.7).
- The session state `pen: Option<PenState{node, subpath}>` lives in `InputState` and is cleared by control change.
- Point editing (double-click a path) gets its own edit mode with anchor and handle hit-testing in local space.

**Commands.**
- `create_node{kind:"path", subpaths|svg}`
- `edit_path{id, ops: [insert{subpath, index, anchor} | move{subpath, index, x, y} | set_handles{…} | delete{…} | close{subpath, closed}]}`
- `boolean_nodes{ids, op, id?}`: groups the operands into a Boolean node, like `group_nodes`.
- `flatten_nodes{ids}`
- `set_boolean_op{id, op}`: via `update_node.patch.boolean_op`.
- Gate: default deny; no view-set additions.

**Hit-test.**
- Fill: `BezPath::contains` in local space (fill rule honoured).
- Stroke: distance to the path ≤ width/2 + 3 view px, computed via kurbo `nearest` per segment.
- Boolean: test the result path.

**MCP.** Everything goes through `dispatch`. `get_node` returns `svg`. docs/agent-api.md gains a path schema
section and a "draw an icon" example.

**Inline text editing (M1b, §2.7).** Options:

| | Mechanism | Strength | Cost | Right when |
|---|---|---|---|---|
| A. Hidden nsh `input()` as IME sink, parley renders (recommended) | Mount a 1×1 (or line-height-sized) transparent `input()` at the caret's view position, `caret(false)`. It receives keys, IME and paste; `on_change`/`on_selection_change`/`on_composition_change` (REG `host.rs:909-962` [V]) dispatch `edit_text`/`set_text_selection`/`set_composition`. Core renders caret, selection (parley `Selection::geometry`, REG `selection.rs:491` [V]) and the composition underline as overlay instances on the rotated, zoomed node. | WYSIWYG: the same shaping as the final render, so nothing reflows on commit. Works rotated and zoomed. Agents can drive the same commands. | Two text models to keep in sync (the field string ↔ the document content); UTF-16 offset mapping (`text_edit.rs` helpers exist [V]); IME candidate window placement depends on the hidden field's frame [U] | default |
| B. Visible native field overlay | Position a styled `input()` over the node while editing | Little code; native caret, selection, IME | AppKit shaping ≠ parley, so line breaks and metrics differ and text reflows on commit; cannot follow rotation (a CSS rotate on the field is [U]); zoom scaling mismatch | Fallback if A's hidden field cannot receive IME |
| C. Own `NSTextInputClient` in the native ext | objc2 implementation on the gpu view | Full control | Leaves nsh's input model; unknown interaction with nsh focus/keymap; macOS-only code | If nsh's input cannot deliver composition events at all |

- **First M1b task: a spike** proving A.
  1. Is the hidden field's z-order above the gpu view?
  2. Does focus transfer from the canvas without stealing shortcuts (`capture_keys` in `ext/kyanbasu-native/src/canvas.rs`)?
  3. Do composition events arrive for Japanese and Chinese IMEs?
  4. Does the candidate window position follow the field frame?
  5. Does blur abort composition?
- All five are [U].
- Commands:
  - `begin_text_edit{id, select: all|end|{start, end}}`: opens gesture "Edit text" and `text_edit`.
  - `edit_text{id, start, end, text}`: a document command. Offsets are in Unicode scalar values for the agent
    API, converted internally to bytes. Usable outside an edit session too, as a range replace for agents.
  - `set_text_selection{anchor, caret}` and `set_composition{text?, cursor}`: **added to `editor_only()` but not
    `changes_view()`**. They are controller-only: refused for a viewer, allowed for the controller without opening
    an undo entry. This is the only gate-set change in M1, so justify it in review.
  - `end_text_edit{commit: bool}`: commit or cancel the gesture.
  - Plus the `acquire` rule of §2.7.

**Tests (M1b).**
- Path round trip via `svg`.
- Boolean union/subtract areas within 1e-3 of the closed form (the probe values), n-ary union, undo of `boolean_nodes`/`flatten_nodes`.
- Hit-test on a crescent (point in the bite → miss).
- Render: dashed stroke coverage ratio; mask AA; rotated path.
- Pen-tool input sequence; anchor undo.
- Text edit:
  - insert/delete/composition produce one undo entry;
  - `acquire` during an idle edit commits and grants control;
  - `acquire` during composition → `busy`;
  - Stop cancels an agent edit;
  - a viewer double-click does not edit;
  - `nsh test` types into the hidden field (if `nsh test` can drive it [U]).

**Risks (M1b).**
- IME through a hidden field (spike first; fallback B).
- Mask atlas pressure at high zoom (tiling, bucket reuse).
- linesweeper pre-1.0 maturity: the fallback is i_overlay behind the same `boolean()` function signature.

### 3.3 M1c: effects (layer blur, background blur, text shadows) and images

**Schema v4.**
- Keep `shadow: Option<DropShadow>`. It is no longer forbidden on text, paths or booleans (`model.rs:416` relaxed).
- Add `layer_blur: Option<Blur{radius: f32, visible: bool}>` and `background_blur: Option<Blur{…}>`.
- Option considered: replace these with `effects: Vec<Effect>` like Figma (multiple shadows, inner shadow).
  - Strength: future-proof.
  - Cost: a migration (`shadow` → `effects[0]`), an agent API break, and a renderer loop over effects.
  - Recommend the minimal fields in M1, and `effects` when multiple shadows are requested.
- `Paint::Image{image: "sha256:<hex>", scale_mode: fill|fit|crop|tile, transform?: [f64;6], opacity: f32}`.
  It is a paint, so images work on rectangles, ellipses, paths, rotated and rounded nodes with no new node kind
  (Figma's model [U]).

**Rendering.**
- Shadows of non-SDF shapes (text, paths, booleans, image-filled shapes with transparency):
  coverage mask → layer → blur → tint → composite at the offset, before the node.
- Rect and ellipse keep the analytic fast path (M0).
- Layer blur: `PushLayer` for the node's subtree, blur, composite.
- Background blur: at the node's position in paint order, end the pass, then copy the intermediate texture's
  region (node AABB + 3σ) to a pooled texture, blur it, draw it masked by the node's shape, then continue.
- Group/frame opacity < 1 with ≥ 2 overlapping visible descendants → isolated layer.
  - This fixes M0's per-item opacity multiplication (`snapshot.rs:178`) and **changes the look of existing
    documents** that relied on it.
  - Gate it on a v4 migration flag, or accept the change. Council/user decide [U].
- Images: textures uploaded lazily from `ImageStore`, mipmapped (our own blit-chain mip generation; wgpu has no
  automatic mips), and LRU-evicted.
  - Images larger than `max_texture_dimension_2d` are downscaled on decode for the GPU; originals are kept for
    save and export.
  - Each image is a separate bind group, so batches split on it like atlas pages.

**Commands and MCP.**
- `import_image{data?: base64, path?: string, name?}` (new MCP tool and CLI subcommand).
  - Decode outside the lock (`Session::prepare_image`; the N7 pattern), then dispatch.
  - Returns `{image: "sha256:…", width, height}`.
  - Gate: requires control, the same as any write.
  - Panel agents: `data` only; `path` → `user_only`, matching the panel's file-lifecycle rule [U: council to confirm].
  - Images then attach via `create_node`/`edit_paint` with `Paint::Image`.
- UI:
  - Insert → Image… (native open panel `pickOpenPath` exists);
  - paste and drag-drop [U: nsh drop support];
  - Inspector image-paint controls;
  - effects section (blur sliders, background blur, shadow on text).
- Image decoders: PNG (`png 0.18.1`) and JPEG (`zune-jpeg 0.5.17`). Other formats are rejected with
  `Validation{path:"image.format"}`. WebP/HEIC are later.

**Tests (M1c).**
- Blur monotonic falloff.
- Background blur samples underlying pixels.
- Text shadow ink offset.
- Image fill modes (fit letterbox, fill crop, tile repeat): pixel probes.
- Decode errors.
- Import → save → reopen with the chosen storage format.
- GC keeps images referenced from undo.

**Risks (M1c).**
- GPU memory from layers: pool and cap, then fall back to no-blur with a logged warning.
- Intermediate texture blit cost: only used when needed.
- Storage format decision latency: **ask now**.

### 3.4 M1d: auto layout and components

**Auto layout schema v5.**
- Frame: `layout: Option<AutoLayout{direction: horizontal|vertical, gap: f64, padding: [t, r, b, l], primary_align: start|center|end|space_between, counter_align: start|center|end, wrap: bool, counter_gap: f64}>`.
- Any child:
  - `layout_sizing: {horizontal: fixed|hug|fill, vertical: …}` (hug is valid for frames with layout and for text);
  - `layout_positioning: auto|absolute`;
  - `min_width`, `max_width`, `min_height`, `max_height`.

Options (engine):

| | Evidence | Strength | Cost | Right when |
|---|---|---|---|---|
| Own engine in `kyanbasu-core/src/layout.rs` (recommended) | n/a (to build) | Exactly Figma's subset (hug/fill/fixed, space-between, wrap, absolute children, rotated children laid out by their AABB, text measured by our parley `TextService`); deterministic; no coupling to nsh's taffy version or features | ~400–600 LOC + tests | the subset is narrow (it is) |
| taffy 0.16.1 (already locked via nsh-core) | probe: row with gap 10, padding 8 → children x = [8, 58, 128], hug 166×28 [V] | Mature flexbox | `TaffyTree` needs feature `taffy_tree`, which adds a `rustc-hash 2.1.5` edge to nsh's locked taffy entry in both lockfiles [V lock diff]. The low-level trait API avoids that but needs ~6 trait impls (`LayoutPartialTree`, `CacheTree`, `LayoutFlexboxContainer`, `LayoutContainingBlock`, …; REG `taffy-0.16.1/src/tree/traits.rs:148-346` [V]) [U: not compiled]. Figma semantics still need a mapping layer. Pinning `=0.16.1` couples us to nsh's version. | CSS-complete layout is wanted |

- Layout runs as normalisation pass 1. It measures bottom-up (hug), arranges top-down (fill), and writes child `x, y,
  width, height` (and the frame size for hug) into nodes.
- Agents therefore read real numbers, undo covers layout, and the renderer is unchanged.
- Manual moves of auto-positioned children are rejected or reinterpreted as reorder (UI drag reorders; an agent
  `update_node{x}` on an auto child → `Validation{path:"x", "managed by auto layout"}`).
- Commands: `update_node.patch.layout` and the sizing fields, plus `add_auto_layout{ids}` (wrap the selection in
  an auto-layout frame, ordered by position).

**Components.** Options:

| | Mechanism | Strength | Cost | Right when |
|---|---|---|---|---|
| Materialised instances (recommended) | `Frame.component: Option<ComponentDef{description}>` marks a main component. `NodeKind::Instance{component: NodeId, children, clip_content, overrides: BTreeMap<NodeId /*source*/, BTreeSet<Field>>}`. Instance children are real nodes with a `source: Option<NodeId>` field (the main-component node they mirror). Normalisation pass 4 re-syncs every instance of a changed main: the structure follows the main, and non-overridden fields copy from the source. | Every node is real, so hit-test, query, export, undo swaps and `changed_ids` work unchanged; agents edit instance children with `update_node` (recorded as an override) | Sync is O(instances × subtree) per main edit; ids for synced children are allocated from `next_id` | default |
| Virtual instances | expanded at scene build with synthetic ids `inst/child` | No duplication | Every query, hit and edit needs id translation; synthetic ids break the 64-char id rule when nested; undo of overrides is a special case | Huge instance counts |

- Structural edits inside an instance (create/delete/move children) → `Validation{path:"instance"}`.
- Deleting a main component detaches its instances in the same transaction (undoable, explicit in
  `changed_ids`). Figma's "missing component" state is out of scope.
- Commands:
  - `create_component{ids, id?, name?}`: wraps, or converts a single frame.
  - `create_instance{component, parent?, index?, x, y, id?}`
  - `detach_instance{ids}`
  - `reset_overrides{ids, fields?}`
- Variants and libraries are out of M1.
- UI: component and instance icons in Layers, "Create component" (Opt+Cmd+K [U]), "Go to main", "Detach",
  "Reset overrides", and a component list panel (simple).

**Tests (M1d).**
- Layout fixtures:
  - hug row/column;
  - fill distributes the remainder;
  - space-between;
  - wrap with counter gap;
  - an absolute child is ignored by flow;
  - a text child reflows with a fill width;
  - a nested hug-in-fill converges in one pass;
  - undo restores the pre-layout state.
- Components:
  - an edit to the main propagates;
  - an override survives a main edit to the same field? (it must keep the override);
  - an override is reset;
  - detach;
  - delete main → instances detached;
  - a structural edit in an instance is rejected;
  - the gate applies to all new commands.

**Risks (M1d).**
- Sync cost with many instances: incremental by dirty source set.
- Auto layout + rotation interactions: layout by AABB, documented.

---

## 4. Dependency resolution proof (required probe)

**Setup.** `rsync` copy of the repo (no `target`, `.git`) to `scratch/opus/ws/kyanbasu`, with
`scratch/opus/ws/acp-universe` symlinked to the real acp-universe for the relative path dependency
(`crates/kyanbasu-acp/Cargo.toml` `../../../acp-universe/...`). Toolchain: `rustc 1.100.1 (20ddd0171 2026-11-25)`,
`cargo 1.102.0` [V]. Original lockfiles were saved as `scratch/opus/{root,native}.Cargo.lock.orig`. Diff tool:
`scratch/opus/scripts/lockdiff.py` (compares `(name, version, source)` sets and dependency edges).

### 4.1 Recommended set (final): what would ship

`crates/kyanbasu-core/Cargo.toml` (copy):
```toml
kurbo = "=0.13.2"        # core geometry: Affine, BezPath, contains/winding, bounds, SVG d, dashing for hit-test
linesweeper = "=0.5.0"   # curve-preserving, n-ary boolean ops on kurbo paths
png = "=0.18.1"          # already locked (render); PNG decode in core's ImageStore
zune-jpeg = "=0.5.17"    # JPEG decode (pure Rust, no image crate)
sha2 = "=0.11.3"         # already locked (via nsh-core); content hashes for images
```
`crates/kyanbasu-render/Cargo.toml` (copy): `zeno = "=0.3.3"` (already locked via swash; masks, dashes).

Results [V, verbatim from `lockdiff.py`]:
```
root:   old=412 new=417 added=5 removed=0
        ADDED kurbo 0.13.2 | linesweeper 0.5.0 | polycool 0.4.0 | zune-core 0.5.5 | zune-jpeg 0.5.17
        DEPS-CHANGED arrayvec 0.7.9 ['serde']     DEPS-CHANGED smallvec 1.16.6 ['serde']
        DEPS-CHANGED kyanbasu-core ['kurbo','linesweeper','png','sha2','zune-jpeg']  kyanbasu-render ['zeno']
        wgpu versions: ['30.0.2']
native: old=387 new=392 added=5 removed=0   (identical additions and edge changes)   wgpu versions: ['30.0.2']
removed lines in `diff orig new`: root 0, native 0
```
- Builds: `cargo check --workspace --all-targets` (root) → `root rc=0`; `cargo check --all-targets` (ext/kyanbasu-native)
  → `native rc=0` (`scratch/opus/check-root.log`, `check-native.log`). After adding `sha2`: `cargo check -p kyanbasu-core`
  and native `cargo check` → `Finished`, `native rc=0` [V].
- **Flag for the council:** `DEPS-CHANGED arrayvec/smallvec ['serde']` happens because linesweeper declares
  `arrayvec = {features=["serde"]}` and `kurbo = {features=["serde"]}`, which in turn enables `smallvec/serde`
  (REG `linesweeper-0.5.0/Cargo.toml:101-107`, `cargo tree -e features` [V]). No version moves and no new packages
  beyond the five, but two existing lock entries gain a `serde` dependency line. If the rule "Cargo.lock diffs additions
  only" is read as "no existing entry changes at all", use **i_overlay =9.3.0** instead. The intermediate native
  resolution with `kurbo + i_overlay + taffy(taffy_tree) + png + zune-jpeg + zeno` (`scratch/opus/native.Cargo.lock.probe-core`)
  showed no edge change on existing entries except the taffy `rustc-hash` edge from `taffy_tree` (it adds `i_float 5.0.0, i_key_sort 0.12.0, i_overlay 9.3.0, i_shape 5.0.0,
  i_tree 0.20.0`), at the cost of losing curves.

### 4.2 Superset probe (all candidates, compiled and tested in release)

A probe crate `crates/kyanbasu-probe` (copy only; source kept at `scratch/opus/probe/src/lib.rs`) with
`kurbo =0.13.2, i_overlay =9.3.0, linesweeper =0.5.0, flo_curves =0.8.1, lyon_tessellation =1.0.23,
taffy =0.16.1 (std, flexbox, content_size, taffy_tree), png =0.18.1, zune-jpeg =0.5.17, zeno =0.3.3,
image =0.25.10 (png, jpeg; dev use only, for JPEG encoding)`.
- `cargo test -p kyanbasu-probe --release` → `test result: ok. 10 passed; 0 failed` [V]. Output is in
  `scratch/opus/probe/probe-output.txt`; the robustness re-run is in `robustness-rerun.txt`.
- Superset root lock: `old=412 new=440 added=28 removed=0`, `wgpu ['30.0.2']` (`scratch/opus/root.Cargo.lock.probe-all`).
  The extra packages include lyon_geom 1.0.20, lyon_path 1.0.19, lyon_tessellation 1.0.23, float_next_after 1.0.0,
  i_* and image's moxcms/pxfm/byteorder-lite.
- Edge changes in the superset: arrayvec/smallvec serde (linesweeper), `rust-i18n-support` and `strum_macros`
  dependency names disambiguated (`itertools 0.11.0`, `heck 0.5.0`) because probe-only crates added `itertools 0.14.0` and
  `heck 0.4.1` alongside (versions of the existing entries unchanged). With `taffy_tree`, `taffy 0.16.1` gains `rustc-hash 2.1.5` in both lockfiles [V].

Two circles r = 50, centres 60 apart (closed form: union 13471.49, A−B 5617.51) [V]:

| Crate | Union area (err) | Subtract area (err) | Output | Time |
|---|---|---|---|---|
| linesweeper 0.5.0 | 13471.60 (8.1e-6) | 5617.54 (5.8e-6) | 1 contour, 11 / 8 curve segments | 0.07–0.10 ms |
| flo_curves 0.8.1 | 13474.70 (2.4e-4) | 5618.54 (1.8e-4) | 1 path, 6 curves | 0.01–0.15 ms |
| i_overlay 9.3.0 | 13459.29 (9.1e-4) | 5613.96 (6.3e-4) | 1 polygon, 111 / 78 points | 0.02–0.04 ms |

Degenerate inputs (union area): identical circles, rects sharing an edge, tangent circles and rounded-rect + circle are
correct for all three. i_overlay is flattened, so its areas are ≈0.1 % low; tangent circles give 2 shapes for
i_overlay and flo_curves, as expected.

Others:
- 40-circle chain: linesweeper single sweep 1.8–3.9 ms, pairwise fold 24–30 ms; i_overlay single pass 0.33–0.95 ms.
- lyon fill of the union: 107 triangles, area err 9.0e-4.
- zeno fill mask coverage err 1.7e-3; dashed/solid stroke coverage 0.675 (expected ≈ 0.667).
- kurbo: `contains` inside/outside correct; rotated bbox sane.
- taffy: hug row → children x [8, 58, 128], 166×28.
- png 4×3 RGBA round trip exact; zune-jpeg decoded 16×8.

### 4.3 Pins and why

| Crate | Pin | Why exact | Where | New to lock? |
|---|---|---|---|---|
| kurbo | `=0.13.2` | linesweeper requires `^0.13.0`; one kurbo for both | core | yes |
| linesweeper | `=0.5.0` | pre-1.0, API churn expected | core | yes (+ polycool 0.4.0) |
| zune-jpeg | `=0.5.17` | decoder correctness/security fixes come with explicit bumps only | core | yes (+ zune-core 0.5.5) |
| png | `=0.18.1` | already resolved; exact pin prevents accidental 0.18.x drift on lock regeneration | core (render already `0.18`) | no |
| sha2 | `=0.11.3` | already locked via nsh-core; exact so we never split digest versions | core | no |
| zeno | `=0.3.3` | must equal swash's resolved version so there is one zeno | render | no |
| i_overlay (fallback only) | `=9.3.0` | if chosen instead of linesweeper | core | yes (+4) |
| taffy (only if chosen over own layout) | `=0.16.1` | must equal nsh-core's resolution | core | no (edge change with `taffy_tree`) |

Nothing else is needed. Base64 for `import_image` uses the agent's existing `base64 0.23.1` [V]. No zip crate
unless storage option C is chosen (it would need its own probe).

---

## 5. Phase plan (confirm order, with scope and dependencies)

| Phase | Scope | Depends on | Foundations it lays |
|---|---|---|---|
| **M1a** (this run) | rotation (all kinds), oriented selection/handles/rotate zones, resize of rotated nodes, rotation-aware reparent, clip chain (rotated + rounded), group kind + fit, marquee, align/distribute, group hit promotion, Arrange menu + inspector, file v2 + migration framework + M0 fixture, extended undo proptest | M0 leftovers fixed (done: `scratch/../fix-m0-leftovers.md`) | `transform.rs`, containers API, `normalize`, `CURRENT_VERSION`/`migrate`, per-instance `xform` + clip chain |
| **M1b** | IME spike first; inline text editing; Path kind, pen tool, point editing, dashed/capped/joined strokes on all kinds, Boolean kind (live) + flatten; mask atlas | M1a transform + normalize | mask atlas (reused by text shadows), `editor_only` controller-only commands |
| **M1c** | render graph (intermediate texture, layers, blur), layer/background blur, shadows on text/paths, group-opacity isolation, images (store, paint, import tool, mips), storage format (user decision), `visual_bounds` export | M1b masks; user storage decision | layer graph |
| **M1d** | auto layout (own engine), components (materialised instances, overrides, detach) | M1a normalize; M1b text measurement in edit; M1c images in components | n/a |

**Arguments considered for reordering.**
- *Text editing to M1a?* No. It is gated on an unverified IME spike and would put this run's deliverable at risk.
- *Images before effects?* Images are independent of the layer graph, but their storage format is a user decision.
  Bundling them with effects in M1c gives time to get it. If the user answers early, images could move into M1b
  alongside paths (both are "new paint sources"). Optional.
- *Auto layout earlier?* It depends on `normalize` (M1a) and is otherwise independent. Keep it in M1d with
  components, because components with auto layout are the main use case.

---

## 6. Unverified assumptions (consolidated)

1. Figma conventions cited as precedent: rotation pivot/X-Y display, shadow-offset rotation, group opacity on ungroup,
   empty-group deletion, marquee on top-level frames, Alt+A… bindings, boolean paints, image-as-paint.
2. `fwidth`-based AA under rotation and the softness of bilinear rotated glyphs: need pixel tests.
3. nsh hidden `input()` as an IME sink: z-order over the gpu view, focus transfer with `capture_keys`, composition
   events, candidate window placement, blur aborts composition, `nsh test` driving it.
4. nsh drag-and-drop and paste of images; Info.plist document-type declaration through apple-ship/nsh.
5. taffy's low-level trait API compiling without `taffy_tree` (not compiled).
6. Performance budgets except the probe timings.
7. That `--cli dispatch` covers every new command (CLI subcommand forms not re-read).
8. The Layers panel's current multi-selection modifiers.
9. Whether M0 PNG export already clips shadows (believed yes from `offscreen.rs:80-87` using geometric bounds; not pixel-tested).
10. The nsh-generated host resolution (`nsh check` / `nsh test`, which build their own host crate graph) was **not**
    probed with the new crates. Only the two Cargo lockfiles and `cargo check` were. The first M1 node that adds a
    crate must run all four gates.

## 7. Artifacts

- This proposal: `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/council/explore-opus.md`
- Probe crate source and outputs: `scratch/opus/probe/{Cargo.toml, src/lib.rs, probe-output.txt, robustness-rerun.txt}`
- Lock evidence:
  - `scratch/opus/{root,native}.Cargo.lock.orig`
  - `{root,native}.Cargo.lock.recommended`
  - `{root,native}.Cargo.lock.recommended.diff`
  - `lockdiff-{root,native}-recommended.txt`
  - `root.Cargo.lock.probe-all`, `native.Cargo.lock.probe-core`
- Build logs: `scratch/opus/check-root.log`, `scratch/opus/check-native.log`
- Diff script: `scratch/opus/scripts/lockdiff.py`
