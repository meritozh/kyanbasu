# Kyanbasu M1 architecture decision record

Date 2026-12-20. Baseline: `main` at `213d550`, clean. This record merges the three council proposals into one set of
decisions for M1 (all four runs) and specifies M1a in enough detail to implement.

**M1a status (2026-12-23):** M1a implementation and 3-round headless QA are complete and approved at `2e27a83` (`../acp-universe` at `06f8428`; 86 workspace tests, 3 native tests, `nsh check` clean, `nsh test` 12/12, both `Cargo.lock` files byte-identical after the `ffda8f5` `nsh 0.10.1` upgrade). The §5.4.6 clarification that a group counts as *entered* only when a **strict descendant** is selected (`2e27a83`) is accepted as part of the spec. Live desktop GUI smoke (`apple-ship dev` / `cua-driver`) was initially blocked by the locked host display ([reviews/m1a-smoke.md](reviews/m1a-smoke.md)) and completed in the post-M1d live session ([reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md), [reviews/m1-live-verify-ab.md](reviews/m1-live-verify-ab.md)). See [architecture.md §8](architecture.md#8-m1a-as-built-2e27a83) for M1a as built.

**M1b status (2026-12-23):** M1b implementation and 2-round adversarial headless QA are complete and approved at `fe73904` (`2e27a83..fe73904`; `../acp-universe` at `06f8428` 44/44; 114 workspace `#[test]` cases + `kyanbasu-acp` `client` binary, 22/22 offscreen Metal pixel tests on Apple M4 Max, 3 native tests, `nsh check` clean, `nsh test` 18/18). Both `Cargo.lock` files changed only in `6c5f184` (`added=7 removed=0`, zero version moves, single `wgpu 30.0.2`, existing `DEPS-CHANGED` strictly within §12 U3) and stayed byte-identical through `fe73904`. Schema v3 (`CURRENT_VERSION = 3`) and both migration fixtures (`m0-v1.kyan`, `m1a-v2.kyan`) are green. Live desktop GUI and macOS AppKit IME checks ran in the post-M1d live session ([reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md), [reviews/m1-live-verify-ab.md](reviews/m1-live-verify-ab.md)). See [architecture.md §9](architecture.md#9-m1b-as-built-fe73904) for M1b as built.

**M1c status (2026-12-23):** M1c implementation and 2-round adversarial headless QA are complete and approved at `bc56356` (`5b24e3c..bc56356`; `../acp-universe` at `06f8428` 44/44; 135 workspace `#[test]` cases + `kyanbasu-acp` `client` binary, 35/35 `kyanbasu-render` tests including 34 offscreen Metal pixel tests on Apple M4 Max, 3 native tests, `nsh check` clean, `nsh test` 21/21). Both `Cargo.lock` files changed only in stage-0 commit `7afe402` (`added=2 removed=0`: `zune-core 0.5.5` and `zune-jpeg 0.5.17`, zero version moves, `DEPS-CHANGED` only `kyanbasu-core 0.1.0`, single `wgpu 30.0.2`, no `image` crate) and stayed byte-identical through `bc56356`. Schema v4 (`CURRENT_VERSION = 4`), embedded deduplicated base64 `.kyan` images (§12 U1/U2), save-time undo-preserving `ImageStore` GC, `import_image` with the `AgentKind::Acp` `path` -> `user_only` guard, and all three migration fixtures (`m0-v1.kyan`, `m1a-v2.kyan`, `m1b-v3.kyan`) are green. Live desktop GUI checks ran in the post-M1d live session ([reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md), [reviews/m1-live-verify-cd.md](reviews/m1-live-verify-cd.md)). See [architecture.md §10](architecture.md#10-m1c-as-built-bc56356) for M1c as built.

**M1d status (2026-12-24):** M1d implementation and 3-round adversarial headless QA are complete and approved at `b0f80a5` (`4f1463f..b0f80a5`; `../acp-universe` at `06f8428` 44/44; 165 workspace `#[test]` cases + `kyanbasu-acp` `client` binary + 2 release 10k timing probes, 36/36 `kyanbasu-render` tests including 35 offscreen Metal pixel tests on Apple M4 Max, 3 native tests, `nsh check` clean, `nsh test` 25/25 TSX + 3 native). Both `Cargo.lock` files stayed byte-identical to `7afe402` across all of M1d (zero new crates, single `wgpu 30.0.2`). Schema v5 (`CURRENT_VERSION = 5`), Auto Layout pass 1, canvas reorder + insertion bar, materialized Components & Instances pass 4 + overrides + U7 delete guard, 10k R12 measurement, and all four migration fixtures (`m0-v1.kyan`, `m1a-v2.kyan`, `m1b-v3.kyan`, `m1c-v4.kyan`) are green. See [architecture.md §11](architecture.md#11-m1d-as-built-b0f80a5) for M1d as built.

**M1 milestone summary and live sign-off (2026-12-24):** All four M1 phases — M1a (`2e27a83`), M1b (`fe73904`), M1c (`bc56356`), and M1d (`b0f80a5`, docs `768ae88`) — completed headless QA and then underwent live desktop GUI verification on the unlocked macOS host (`apple-ship dev` on `nsh 0.10.1` + `cua-driver` + real external MCP stdio / `--cli` + in-app Claude and Codex ACP sessions). Six live desktop defects were fixed with regression tests in `3af2cce`, `f73232d`, and `789b345`, independently re-verified on the live window, and approved by adversarial review with 0 blocking findings ([architecture.md §12](architecture.md#12-post-m1-live-desktop-gui-verification-fixes-and-sign-off-789b345), [reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md), [reviews/m1-live-verify-ab.md](reviews/m1-live-verify-ab.md), [reviews/m1-live-verify-cd.md](reviews/m1-live-verify-cd.md)). Final gates at `789b345` (`../acp-universe` at `06f8428` 44/44, both `Cargo.lock` files byte-identical to `7afe402`, committed `m0-v1`..`m1c-v4` fixtures untouched): `cargo test --workspace` 168 passed / 0 failed / 2 ignored (36/36 `kyanbasu-render` with 35 Metal pixel tests), native `cargo test` 4 passed, `nsh check` clean, `nsh test` 31 TSX + 4 native passed. In the master live ledger, 21/40 rows are fully `[x]` and 19/40 compound rows remain honestly `[ ]` due to host/driver constraints (including no installed Japanese IME input source on the host; Simplified Chinese Pinyin `SCIM.ITABC` was verified live).

**Sources** (copied into the repo by the first M1a node):
- `docs/research/m1/explore-opus.md`
- `docs/research/m1/explore-astra.md`
- `docs/research/m1/explore-carbon.md`

The scratch probes stay under `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/{opus,astra,carbon}/`.

**Labels.**
- **[V]** means verified: a council member read the code at a cited line or ran a command in a probe.
- **[U]** means unverified: a design target, a claim about Figma's behaviour, or behaviour that has not been executed.
- A decision is binding for the implementer unless the record marks it [U]. In that case the implementer checks it
  first and reports any contradiction instead of working around it.

---

## 1. Goal, non-goals, invariants

**Goal.** M1 delivers these eight features:
1. rotation;
2. pen tool and vector paths, including dashed strokes and boolean ops;
3. inline on-canvas text editing with IME;
4. marquee selection plus multi-selection operations (align, distribute, group/ungroup);
5. layer blur and background blur, plus text shadows;
6. images;
7. auto layout;
8. components.

Every feature must have:
- a UI entry point;
- an agent entry point (MCP and CLI through `dispatch`);
- undo/redo;
- coverage in `docs/agent-api.md`;
- tests.

**Non-goals for M1.**
- Skew and flip. The transform model leaves room for flip later (§4.1).
- Multiple shadows and inner shadows. An `effects` list comes when it is requested.
- Component variants and libraries.
- A marquee for the viewer while an agent controls (§5.4.5).
- Transform-aware glyph rasterisation for rotated text.
- WebP, GIF and HEIC images, unless the user chooses otherwise in §12 U2.

**Invariants. These are binding and every node re-checks them.**
- Every edit goes through `Session::dispatch`. Undo stays an `Arc<Node>` swap (`history.rs` `Entry`).
- Exclusive control holds for every new command:
  - the core gate (`session.rs` `check_gate`) and the TSX `canEdit()` (`src/store/editor.ts:43`);
  - the user is read-only while an agent controls;
  - Stop and `stopped_by_user` behave as in M0;
  - external MCP uses `begin_work`/`end_work`.
- The renderer reads immutable snapshots only.
- Every M0 document must still open. Migration is versioned (§4.6).
- The camera works in points, and pixel = point × `frame.scale()`.
- After the approved 0.10.1 upgrade, no further upgrade or downgrade of:
  - nsh (`nsh.json` `>=0.10 <0.11`, 0.10.1 installed);
  - wgpu (one 30.x, at 30.0.2);
  - the Rust toolchain (1.100.1);
  - apple-ship;
  - any locked crate version.
- The `nsh-core`/`nsh-gpu` dependencies use 0.10.1. The `nsh-dev =0.10.1` pin under `cfg(any())` keeps the generated
  host graph aligned without linking dev tooling into the app. New crates are pinned exactly (`=x.y.z`).
- Cargo.lock diffs are limited to the approved nsh 0.10.1 upgrade and its forced nsh dependencies, in both the root
  lock and `ext/kyanbasu-native/Cargo.lock` (§4.11).

---

## 2. Where the council agrees

All three proposals agree on the following. These are now decisions.

1. **Model.**
   - Extend the current flat `HashMap<NodeId, Arc<Node>>` reducer. Do not move to a component-arena or render-graph
     model (astra §2 options A/B/C).
   - Every node gets a rotation about its box centre. `x, y, width, height` stay the unrotated, parent-relative box,
     so M0 files are documents with rotation 0.
2. **Groups.** Add a new `NodeKind::Group`:
   - no fills, stroke, radius or clip;
   - auto-fit to its children;
   - world positions are preserved on group and ungroup;
   - the group is created at the frontmost member's slot.
3. **Align and distribute.** Both use world AABBs of rotated members.
4. **Marquee.** It changes selection only and never produces an undo entry.
5. **Versioning and migration.** The file version bumps, migration runs on JSON before deserialisation, versions
   newer than the build are rejected with `Validation{path:"version"}`, and save always writes the current version.
6. **Inline text editing.**
   - A native nsh `input()` is the IME sink. The text itself is rendered by parley in the canvas.
   - Astra's probe showed that marked/preedit text and its commit reach an overlay `Input` above a real `gpu_view`
     [V]. Candidate-window placement is [U].
   - The viewer can never enter a text edit.
7. **Images.**
   - Image bytes are content-addressed (`sha256:<hex>`) and kept outside undo. Nodes hold references, so undo stays
     pointer swaps.
   - The on-disk format is a user decision.
   - Decoding happens outside the editor mutex (the N7 pattern).
8. **Auto layout.**
   - An own Figma-subset engine lives in core. Opus and carbon recommend it; astra's `taffy =0.15.1` is rejected
     because `taffy 0.16.1` is already locked through nsh-core.
   - Carbon found that taffy's default `flexbox_balance` feature breaks nsh-core's exhaustive match [V].
9. **MCP surface.**
   - Everything goes through the existing `dispatch` tool via schemars. The only new tool in M1 is `import_image`
     (M1c).
   - The CLI reaches everything through `Kyanbasu --cli call dispatch '<json>'` (`crates/kyanbasu-agent/src/client.rs:103` [V]).
10. **Phase order.** M1a → M1b → M1c → M1d is confirmed (§9).

---

## 3. Resolved disagreements

| # | Topic | opus | astra | carbon | Decision and trade-off |
|---|---|---|---|---|---|
| D1 | Rotation unit and type | f64 degrees, CW, centre | radians `(−π, π]` | f32 degrees | **f64 degrees, CW in y-down space, about the box centre, normalised to `(−180, 180]`.** The box fields are f64 (`model.rs:182-184` [V]), and degrees are what agents and the inspector speak. |
| D2 | Rotated frame clip | analytic clip chain | stencil or offscreen | analytic clip chain, measured | **Analytic SDF clip chain** with a scissor used only for culling. Carbon measured it on Metal: 178 AA levels in 1 draw call versus 0 levels for 1× stencil and 2 for 4× MSAA stencil [V scratch]. Cost: per-fragment chain walk; depth is capped (§4.4). |
| D3 | Multi-selection box | oriented when all members share a rotation, otherwise AABB | AABB | always AABB | **Opus's rule.** It costs a few lines. Without it, the box would grow and jitter while a multi-selection is being rotated. |
| D4 | Rotate handle | 4 corner zones, 4 enum variants | handle offset | top stem plus corner ring | **4 corner zones that all report one `Handle::Rotate` (`"rotate"`).** The corner identity is not needed for the math, and nsh has no rotate cursor [V `effects.rs:1328-1370`]. |
| D5 | When group fit runs | `normalize` at batch end or `CommitGesture` | (n/a) | inside `Document::apply` | **Opus.** `Drag::update` emits patches built from press-time parent-space values (`tools.rs:399`, `:461`). A fit in the middle of a gesture would re-base children under those patches. World queries never read a group's stored box (§4.3). |
| D6 | Marquee lifecycle | opens a "Select" gesture like Pan | commands Begin/Update/CommitMarquee | no document gesture | **A "Select" gesture, as Pan does** (`tools.rs:207`, `:312`, `:391` [V]). PointerUp commit, lost-pointer-up recovery and Escape/cancel already work for gestures. Cost: `acquire` returns `busy{gesture_label:"Select"}` while a marquee is active. |
| D7 | The box of auto-sized text | normalize pass 0 writes the laid-out size into the node | (n/a) | (n/a) | **Pass 0 (§4.2).** Today the stored box and the drawn box differ (`snapshot.rs:194` [V]). Pivot, align, group fit and reparent need one box. |
| D8 | Schema version policy | one bump per run (v2–v5) | v2 | v2 only, additive serde defaults afterwards | **One bump per phase that changes the schema** (v2 M1a, v3 M1b, v4 M1c, v5 M1d). The file structs use `deny_unknown_fields`, so an older build would reject a newer file with an unknown-field error. A version check gives the clear "saved by a newer Kyanbasu" error instead. Each step is a pure `Value` transform. Carbon's `assets` key is **not** part of v2 (§4.6). |
| D9 | Command naming | explicit `ids` (`rotate_nodes`, `align_nodes`…) | mixed | `rotate_selection` | **Explicit `ids` everywhere.** Selection is editor state, and agent batches must be deterministic. UI batches pass the current selection. |
| D10 | Affine math in M1a | kurbo `=0.13.2` | own `Transform2D` | kurbo with `serde` | **Own small `Affine` in `crates/kyanbasu-core/src/geometry.rs`, with no new crate in M1a.** No one probed kurbo alone against both lockfiles. Carbon's `serde` feature turns on `smallvec/serde`, which adds an edge to an existing entry. M1b adds kurbo and converts trivially (`kurbo::Affine::new([f64;6])`). |
| D11 | Path rendering (M1b) | zeno CPU masks in an R8 atlas | lyon, if it resolves | lyon_tessellation plus 4× MSAA in one pass | **lyon_tessellation plus 4× MSAA** when a frame contains paths. Carbon measured it in the real stack: 497 µs GPU for 1,000 paths, zoom-independent caching [V scratch]. It needs an explicit shared `PipelineLayout`, because wgpu 30.0.2 `layout: None` fails across pipelines [V scratch]. Fallback: zeno masks (opus §3.2). |
| D12 | Booleans (M1b) | live `Boolean` container | stored flattened result | destructive `BooleanOp` producing a path | **Destructive by default** (`boolean_nodes` produces a Path, operands are retired, and undo restores them). It is one command with no extra normalize pass and no per-frame recompute. A live boolean is a user option (§12 U4). |
| D13 | Path storage (M1b) | anchor list with in/out handles | command list | canonical SVG `path_data` | **A canonical absolute SVG `d` string in node-local points.** It is compact and easy for agents to write; kurbo parses and serialises it. Point editing addresses anchors by `(subpath, index)` derived from the canonical form. Handle symmetry is not stored; it is derived from collinearity. |
| D14 | Text-edit session (M1b) | a long-lived gesture "Edit text" | transient state; acquire cancels the preedit | editor state with a base version, not a gesture | **Carbon's mechanism with opus's policy (§4.7).** The session is editor state holding a base version. An idle session is committed by `acquire`. `acquire` returns busy during an IME composition. Stop cancels an agent's session. A session held as a minutes-long gesture would block unrelated commands from the controller's other origins. |
| D15 | Effects schema (M1c) | `shadow` plus `layer_blur` and `background_blur` | an `effects` list plus text shadows | either | **Minimal fields:** keep `shadow` (now allowed on text and paths), and add `layer_blur` and `background_blur` as `Option<Blur{radius, visible}>`. No M0 payload changes. |
| D16 | Image node (M1c) | `Paint::Image` only | `CreateImage` node | `Paint::Image` plus `NodeKind::Image` | **`Paint::Image` only.** `import_image` creates a Rectangle with an image fill. Corners, strokes, rotation and effects then come for free, and there is no second render path. |
| D17 | Components (M1d) | materialised instances (real nodes with `source`) | definitions table plus overrides | virtual expansion in `Scene::build` with slot paths | **Materialised instances.** Hit-test, `get_node`, `update_node`, export, inline text editing and undo keep working on real nodes without synthetic ids. Cost: sync is O(instances × subtree) per main edit, plus larger files. M1d measures this, and if the 10k budget fails it can switch to virtual expansion with that measurement as evidence. |
| D18 | Auto layout results (M1d) | written into nodes by normalize pass 1 | derived in snapshot | derived in `Scene::build` plus a settle write-back | **Written into nodes by normalize.** There is one truth: agents read real numbers, undo covers layout, and the renderer is unchanged. |
| D19 | Deleting a main component with live instances (M1d) | detach the instances | (n/a) | reject | **Reject with `Validation{path:"component"}`** unless the instances are in the same delete or already detached. This is explicit and loses nothing (§12 U7). |

---

## 4. Cross-cutting decisions

### 4.1 Transform model

- **Storage.** `NodeInit` gains `#[serde(default)] pub rotation: f64`. The value is degrees, clockwise on screen
  (y-down), about the box centre.
  - It is normalised on write (create, patch, migrate) to `(−180, 180]`, and `−0` is stored as `0`.
  - It must be finite. Otherwise the error is `Validation{path:"rotation"}`.
  - `x, y, width, height` remain the **unrotated** box relative to the parent's unrotated local origin.
- **Local transform.** `local(n) = T(x + w/2, y + h/2) · R(θ) · T(−w/2, −h/2)`, where θ is in radians. A positive θ
  is clockwise in y-down space. At θ = 0 this is exactly M0's translation.
- **World transform.** `world(n) = world(parent) · local(n)`, and for roots `world = local`. Containers only rotate
  and translate (resize rewrites descendant boxes), so every world transform is rigid (SE(2)). This preserves SDF
  distances, radii, stroke widths and font sizes.
- **Affine type.** `geometry.rs` gains `Affine { a, b, c, d, e, f }` (f64). It maps `(u, v) → (a·u + c·v + e,
  b·u + d·v + f)`, kurbo's convention, so M1b converts with `kurbo::Affine::new([a,b,c,d,e,f])`. Its methods are
  `IDENTITY`, `translate`, `rotate_deg`, `mul`, `inverse`, `apply(Point)`, `linear_apply(Vec)`,
  `rotation_deg()`, and `is_translation()` (with a 1e-9 tolerance).
- **Rotation-aware reparent.** This is `move_nodes{preserve_world:true}` and the reparent path inside
  group/ungroup:
  - `θ' = θ_world(n) − θ_world(new_parent)` (normalised);
  - `c' = world(new_parent)⁻¹ · world_centre(n)`;
  - `x' = c'.x − w/2`, `y' = c'.y − h/2`.
  - The result is exact up to float error. Test: round-tripping through a rotated frame returns the world corners
    within 1e-9.
- **Flip later.** Flip can be added as `flip_x`/`flip_y` booleans composed as scale(−1) in `local()`. Nothing in M1
  uses it.
- **Text auto-size pivot.** The pivot is the centre of the stored box. After pass 0 (§4.2) the stored box equals the
  laid-out box, so the pivot moves when text reflows. This is accepted (Figma does the same [U]).

### 4.2 One box for auto-sized text (normalize pass 0)

- `Document::normalize` (§4.3) runs pass 0 first. Pass 0 writes the laid-out `width`/`height` into `AutoWidth`
  text nodes (both fields) and `AutoHeight` text nodes (height).
- It measures through a `Measure` trait that `Session` implements with its existing `TextService`, the same layout
  cache that `Scene::build` uses.
- **Keep** `Scene::build`'s substitution at `snapshot.rs:194` as the fallback while a gesture is open. Normalize
  never runs mid-gesture: an agent's `begin_gesture` + `update_node{content}`, or an inspector edit inside a
  gesture, can change text before the commit. When no gesture is open, a `debug_assert` checks that the stored
  size and the laid-out size agree within 0.01. The Text tool creates its node without a gesture (`tools.rs:313` [V]),
  so normalisation applies to it at the end of its batch.
- **On `open`.** Pass 0 runs once as part of loading. Its size changes do not mark the document dirty: fonts differ
  between machines, so the saved token is set after normalisation.
- **Tests.**
  - After `create_node` of an AutoWidth text, the stored width equals the laid-out width.
  - `rotate_nodes` pivots on the laid-out centre.

### 4.3 Containers API and the normalize pass

- **Containers API (M1a).** In `model.rs`, `NodeKind` gains:
  - `children() -> &[NodeId]`, implemented for Frame and Group (later Instance);
  - `children_mut() -> Option<&mut Vec<NodeId>>`;
  - `accepts_child(&NodeKind) -> bool`.
- **Literal `NodeKind::Frame` match sites to move to the containers API** [V opus grep]:
  - `document.rs:106` (`target`);
  - `:119` (`siblings`);
  - `:166` (`duplicate`);
  - `file.rs:51` (save `nested`);
  - `:122` (import);
  - `snapshot.rs:221` (`Scene::build` recursion);
  - `session.rs:258` (`SetLayerExpanded`).
- **Sites that stay frame-only:**
  - `snapshot.rs:456` `frame_at` (drawing tools create nodes inside frames, not groups);
  - `clip_content`;
  - `corner_radius` validation.
- **`Document::normalize(&mut self, dirty: &BTreeSet<NodeId>, measure: &mut dyn Measure)`.** It runs inside the
  locked transaction.
  - **When.** It runs (a) at the end of a batch, when no gesture is open after the batch, and (b) at
    `CommitGesture`, before the gesture's `Entry` is computed. It never runs while a gesture is open.
  - **Input.** The ids the batch or gesture touched, plus their ancestors. They come from a pointer diff against
    the batch or gesture start (as `history.rs::changed`).
  - **Passes, bottom-up per dirty chain:**
    - 0: text measure (M1a);
    - 1: auto layout (M1d);
    - 2: group fit (M1a);
    - 3: reserved;
    - 4: instance sync (M1d).
  - Every pass writes through the normal `edit()` path, so `changed()` and the undo `Entry` pick its changes up
    with no new history code.
  - **Invariant.** `normalize` is idempotent. Test: a second run leaves every node `Arc::ptr_eq`.
- **Group fit (pass 2).**
  - Let `U` be the union of the children's oriented boxes in the group's local axes: each child's 4 corners mapped
    by `local(child)`, then min/max.
  - If `U ≠ [0,w]×[0,h]`:
    - shift every direct child by `−U.min`;
    - set `w, h = U.size`;
    - set the group centre to `local(group)·U.centre` in parent space, then `x = c.x − w/2` and `y = c.y − h/2`.
  - The rotation is unchanged, and world positions are invariant.
  - Nested groups fit bottom-up.
  - **An empty group is deleted in the same transaction and its id retired.** Its last child can disappear by
    delete or by a move out.
- **World queries never read a group's stored box.** Commands that need group geometry inside a batch use a derived
  `world_aabb(id)`: the union of the descendants' oriented boxes. These are `align_nodes`, `distribute_nodes`, the
  `rotate_nodes` pivot, the marquee and the selection overlay. A stale stored box is only a looser local frame,
  never a wrong world position. Test: `group_nodes` then `align_nodes` in one batch equals the same commands in two
  batches.

### 4.4 Clipping: analytic clip chain

- **Core.**
  - `Scene::build` emits `clips: Vec<Clip>` with `Clip { inv: Affine (world → clip-local), size: (w, h), radii: [f32; 4],
    parent: Option<u32> }`. There is one entry per frame with `clip_content`.
  - `Geometry` and `DisplayItem` replace `clip: Option<Rect>` with `clip: Option<u32>`, and add
    `clip_aabb: Option<Rect>`: the intersection of the chain's world AABBs, used for culling and the scissor.
- **Core users of the chain.** `hit()`, `frame_at()`, overlay handle visibility and `bounds(None)` (zoom-to-fit uses
  `aabb ∩ clip_aabb`, as today) call `clip_contains(p)`. It walks the chain and tests each `rounded_box(inv·p) ≤ 0`.
- **Render.**
  - Clips go to a storage buffer at the next free binding of the existing bind group.
  - Each `Instance` carries `clip: u32`, where 0 means none and n refers to `clips[n-1]`.
  - The fragment shader multiplies coverage by each clip's SDF coverage, walking at most **8** levels. Deeper chains
    fall back to the AABB scissor for the remaining levels; this is documented.
  - The scissor stays as the culling bound, equal to `clip_aabb`. Batches split on scissor changes as today.
- **Visible change.** Frames with `corner_radius` now clip their children at the rounded corners. M0 clipped to the
  square rectangle. The M1a changelog in `docs/architecture.md` must say so (§11 R3, §12 U6).
- **Pipelines.** M1a keeps the single instanced pipeline. Any node that adds a second pipeline must use an explicit
  shared `PipelineLayout` (carbon gotcha [V scratch]).

### 4.5 Render pass structure per phase

- **M1a** (still a scene pass plus an overlay pass).
  - `Instance` gains `xform: [f32; 6]`: the world affine of the local box, in points, in the §4.1 order.
    `rect` becomes local `(0, 0, w, h)`.
  - The vertex shader computes `world = xform · (local corner ± margin)`, then
    `pixel = (world − camera)·zoom·scale`, using the existing camera uniform.
  - Local coordinates stay interpolated, so `roundedBox`, `ellipse`, gradients, strokes and the analytic
    `boxShadow` are unchanged. `fwidth` AA under rotation is [U]; pin it with a 45° pixel test.
  - Shadow offset `(x, y)` is in **local** space and rotates with the node, as CSS `box-shadow` does under a
    transform. This is documented (§12 U6).
  - Glyph instances get the text node's xform.
    - When `xform.is_translation()`, M0's pixel snapping and subpixel bins are kept.
    - Otherwise the axis-aligned mask is sampled bilinearly with bin 0 and no snapping. The atlas sampler is
      already linear (`atlas.rs:122-123` [V]). Slight softness is accepted.
  - OUTLINE, HANDLE and the new MARQUEE overlay instances take an oriented transform. Handles stay screen-aligned
    squares placed at oriented positions.
- **M1b.**
  - An explicit shared `PipelineLayout` for the shape/glyph pipeline and a new path pipeline.
  - When the display list has ≥ 1 path, the scene pass renders into a pooled 4× MSAA attachment
    (`StoreOp::Discard`) that resolves to the target. Otherwise it renders at 1× as today.
  - Tessellations are cached per `(node id, rev)`.
  - Dashed strokes on rect and ellipse go through the path pipeline; the fill stays on the SDF path.
- **M1c.**
  - The display list compiles to `Draw(range) | PushLayer{bounds, opacity, effects} | PopLayer | Backdrop{shape, radius}`.
  - When any layer or backdrop exists, the scene renders into a pooled intermediate `T_scene`
    (`RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_SRC`) and is blitted to `frame.target()`.
    - The frame target is not sampleable, because `GpuFrame::target()` is a `&TextureView` and the surface and
      offscreen usages lack `TEXTURE_BINDING` [V opus and carbon].
    - Otherwise the direct path is kept.
  - Blur:
    - separable premultiplied Gaussian;
    - σ = radius / 2 (consistent with M0's `sigma = blur * 0.5`);
    - 2^k downsample while σ_px > 16.
  - The texture pool is keyed by size bucket and trimmed after 2 unused frames.
  - The overlay pass stays last.

### 4.6 Schema versioning and M0 migration

- **Version handling.**
  - `pub const CURRENT_VERSION: u32` lives in `file.rs`, and `Document::default().version = CURRENT_VERSION`.
  - In memory a document is always current, and `Document::validate` requires `version == CURRENT_VERSION`
    (`document.rs:21`).
- **`Document::open`.**
  - Parse to `serde_json::Value` and read `version`.
  - Reject `0` or anything above `CURRENT_VERSION` with `Validation{path:"version"}`, message "saved by a newer
    Kyanbasu (version N); this build reads up to M".
  - Run `migrate(&mut value, from)`, a chain of pure `fn vN_to_vN1(&mut Value) -> ResultOf<()>` steps.
  - Then deserialise as today (replacing the check at `file.rs:89`).
- **Steps.**
  - **v1 → v2 (M1a).** It sets `version: 2`. Every other change is a serde default (`rotation = 0`), and the step
    still exists so the chain is exercised from day one. There is no `assets` key in v2.
  - The `Group` kind is part of v2. Both v2 changes land in M1a, so v2 is final when M1a ships.
  - v2 → v3 (M1b): stroke dash/cap/join defaults and the `path` kind.
  - v3 → v4 (M1c): blur fields; the image storage layout per §12 U1.
  - v4 → v5 (M1d): layout and component fields.
- **Save.** Save always writes `CURRENT_VERSION`, so saving an opened M0 file upgrades it. The atomic temp + rename
  save is unchanged.
- **Fixture.** `crates/kyanbasu-core/tests/fixtures/m0-v1.kyan` is **generated by the current M0 code before any
  schema change**. It is the first coding step of M1a. It contains:
  - a frame with `clip_content` and a corner radius, holding a child that overflows the corner;
  - a gradient rounded rectangle with a shadow;
  - an ellipse with a stroke;
  - a Latin and a CJK text node (one AutoWidth, one Fixed);
  - a locked node and a hidden node;
  - a nested frame;
  - a non-empty `retired` set.
- **Fixture tests.**
  - The fixture opens node by node equal to the expected values, with rotation 0. **Exception:** pass 0 (§4.2)
    rewrites the auto-sized axes of text on open, and the result depends on the fonts of the machine. For those
    axes (width and height of AutoWidth, height of AutoHeight), node A asserts the stored M0 values, and from node B1b
    on, the test asserts that the stored size equals the laid-out size instead.
  - Save writes `version: 2`, and reopening gives an equal document.
  - `version: 99` is rejected.
  - Later phases add `m1a-v2.kyan` and so on in the same way.

### 4.7 Text editing versus exclusive control (policy fixed now, built in M1b)

- **State.**
  - `EditorState.text_edit: Option<TextEdit{node, base: Version, anchor, caret, composition: Option<{text, cursor}>}>`.
  - The live `parley::PlainEditor` is in `TextService`.
  - The document holds committed text only, updated live per keystroke. Preedit text exists only in `text_edit` and
    in the overlay. It never enters the document, a save or an undo entry.
- **Undo.** Ending the session pushes one `Entry` labelled "Edit text", built from `base` to the current version.
  `end_text_edit{commit:false}` (Escape) restores `base` and pushes nothing. An empty text created by the Text tool
  is deleted.
- **Auto-commit.** These first commit an idle session (no composition):
  - any other document command from the controller;
  - Undo and Redo;
  - Save;
  - `acquire`.
- **Control transitions.**

  | Event | Behaviour |
  |---|---|
  | `acquire` with an idle user session | In one publication: commit (`Entry` "Edit text", origin of the session), close `text_edit`, grant control |
  | `acquire` during an IME composition | `busy{gesture_label:"Edit text"}` |
  | Stop while an agent owns a session | Restore `base` and close; already-committed entries stay undoable; then `SetControl(User)` |
  | Any `SetControl` | Clears `text_edit` (after the rules above). The native side sees `None` and blurs or unmounts the sink [U: blur aborts marked text] |
  | Viewer | A double-click lowers to click-select (`lower_view`); the sink is never mounted while `canEdit()` is false |

- **Sink lifetime.** The canvas mounts a hidden input keyed by the active text node. Late callbacks retain the old node ID.
  During composition the bridge ignores host selection offsets because they include marked text.
- **Origin.** The native bridge receives sink events and dispatches every text command as `Origin::Input`, the same
  origin that opened the session. The inspector Content field (`Origin::Ui`) stays commit-on-blur and is refused
  with `busy` while an inline session is open.
- **Agent surface.**
  - `edit_text{id, start, end, text}` is a range replace in Unicode scalar offsets, usable without a session.
  - `begin_text_edit`, `set_text_selection`, `set_composition` and `end_text_edit` are for deterministic tests.
  - `set_text_selection` and `set_composition` are classified like `SetTool`: editor-only, controller-only, no undo.
    This is the **only** gate-set change in M1, and the M1b review must check it.

### 4.8 Gate rules for new commands

- The gate is default-deny [V `session.rs:530`, `command.rs:223-240`]. Any new `Command` that is not added to
  `changes_view()` or `editor_only()` is automatically:
  - refused for the user while an agent controls (`agent_working`);
  - refused for an agent without control (`not_in_control` or `stopped_by_user`).
- **M1a adds no view-set entries.** Every new command needs a gate test:
  - user while an agent controls → `agent_working`;
  - agent without control → `not_in_control`;
  - after Stop → `stopped_by_user`.
- TSX disables every new control on `!canEdit()`. Menu items use `disabled: !canEdit() || <selection too small>`.

### 4.9 MCP and CLI surface conventions

- **New commands** are `Command` variants with `#[serde(tag="type", rename_all="snake_case")]` and explicit `ids`.
  They appear in the `dispatch` schema automatically. Coordinates are world points unless a field name says
  otherwise.
- **`NodeInfo`** (`get_node`, `query_nodes`) adds:
  - `world_transform: [f64; 6]` (§4.1 order);
  - `world_rotation: f64`;
  - `corners: [Point; 4]` (world TL, TR, BR, BL of the local box).
  - `bounds` stays the world AABB. It equals M0's value when every rotation is 0, and an agent e2e test asserts this.
- **`hit_test`.**
  - `Handle` gains `rotate`.
  - The input gains `deep: bool` (default false, giving the same group promotion as the mouse, §5.4.6).
- **Kinds.** `query_nodes` accepts `kind:"group"`.
- **Documentation.** Every phase updates `docs/agent-api.md`:
  - conventions (units, transform definition with a worked example);
  - commands;
  - error kinds;
  - one example batch.

### 4.10 Performance budgets (release build, M-series Mac; targets [U] unless marked)

| Path | Budget |
|---|---|
| Scene rebuild, 10k nodes, no text change | ≤ 2 ms (M0 budget); the transform adds one affine multiply per node |
| `normalize` per command | ≤ 0.5 ms typical |
| Hit-test, 10k nodes | ≤ 1 ms (AABB reject, then inverse transform) |
| Marquee update | ≤ 2 ms per pointer move at 10k (AABB filter, then OBB SAT) |
| GPU, 1,000 clipped rotated SDF nodes | 0.34–0.75 ms [V carbon scratch] |
| Full M1 frame, 1,000 nodes, 5 blurs | 1.10–2.32 ms median [V carbon scratch] |
| Boolean on 2 operands | ≤ 0.2 ms (linesweeper 0.07–0.10 ms [V opus probe]) |

### 4.11 Dependencies, pins and lockfile procedure

| Phase | Crate | Pin | Status |
|---|---|---|---|
| M1a | none | (none) | Own `Affine` (D10). **Both Cargo.lock files must be byte-identical after M1a.** |
| M1b | kurbo | `=0.13.2`, default features | candidate; compiled in both probes; needed by linesweeper |
| M1b | linesweeper | `=0.5.0` (+ `polycool 0.4.0`) | candidate; functionally verified (opus probe: union error 8.1e-6) |
| M1b | lyon_tessellation | `=1.0.23` (+ `lyon_path 1.0.19`, `lyon_geom 1.0.20`, `float_next_after 1.0.0`) | candidate; measured in carbon scratch; only the direct dependency is pinned |
| M1b fallback | i_overlay | `=9.3.0` | used if §12 U3 is answered "strict"; loses curves |
| M1c | png | `=0.18.1` | already locked |
| M1c | zune-jpeg | `=0.5.17` (+ `zune-core 0.5.5`) | candidate; `cargo check` verified (opus) |
| M1c | sha2 | `=0.11.3` | already locked (via nsh-core) |
| M1c | base64 | `=0.23.1` | already locked (kyanbasu-agent); used by core only if U1 is embedded |
| M1c option | image | `=0.25.10`, `default-features=false` | only if U2 wants WebP or GIF; adds more packages |
| M1d | none | (none) | own layout engine |

**Lockfile procedure.** This applies to every node that adds a crate.
1. Save both lockfiles before the change.
2. After the change, run `python3 -I /Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/opus/scripts/lockdiff.py`
   on root and native (or a copy committed under `scripts/`). The diff must show:
   - `removed=0`;
   - no version change;
   - exactly one `wgpu 30.0.2`.
3. Any `DEPS-CHANGED` line on an existing entry must be inside the scope approved in §12 U3.
4. Run all four gates. The nsh host graph that `nsh check` and `nsh test` resolve has not been probed with any new
   crate [U].
5. If something needs a newer nsh or wgpu, stop and report.

Unexplained probe noise: opus's superset probe also disambiguated dependency names in existing entries
(`itertools`, `heck`), caused by probe-only crates. The recommended sets did not show this. Re-check it in M1b.

---

## 5. M1a specification (implementation-grade)

### 5.1 Schema v2

```rust
// model.rs NodeInit (appended)
#[serde(default)] pub rotation: f64,          // degrees CW, about the box centre, normalised to (-180, 180]
// NodePatch
#[serde(default, skip_serializing_if = "Option::is_none")] pub rotation: Option<f64>,
// NodeKind (new variant), Kind (new variant `Group`, JSON "group")
Group { #[serde(default)] children: Vec<NodeId> },
```

- **Group validation** (`NodeInit::validate`): `fills.is_empty() && stroke.is_none() && shadow.is_none() &&
  corner_radius == [0;4]`; otherwise `Validation{path:"group"}`. Opacity, visibility, locked and rotation are
  allowed.
- **`create_node{kind:"group"}`** is rejected with `Validation{path:"children"}`. Agents use `group_nodes`. File
  import accepts groups with children.
- **Ordering rule for nodes.** Group lands with node D1; rotation lands with node B1. Both are v2, and M1a ships v2
  once.

### 5.2 Snapshot types and the B1 → B2 seam

- **After nodes B1 and B1b (core rotation).**
  - `Geometry` and `DisplayItem` gain:
    - `transform: Affine` (world, mapping the local box `[0,w]×[0,h]`);
    - `size: (f64, f64)`;
    - `aabb: Rect` (world AABB of the 4 corners).
  - They **keep `rect` temporarily**, defined as the axis-aligned box of size `size` centred on the world centre.
    It is identical to M0 when θ = 0.
  - The renderer and the overlay still use `rect` and `selection_bounds: Option<Rect>`, so rotated nodes **draw
    unrotated around their true centre** until B2. This is known and accepted for one node.
  - Hit-testing already uses `transform.inverse()` plus the local shape test.
  - `clip` stays `Option<Rect>`. For a rotated `clip_content` frame it is the frame's world AABB, a conservative
    clip, until B2 replaces it with the chain.
  - Every M0 render pixel test stays green.
- **After node B2 (render rotation and clip chain).**
  - `rect` is removed. The renderer uses `transform` and `size`.
  - `Overlay.selection_bounds: Option<Rect>` becomes `selection: Option<OrientedBox{transform: Affine, size}>`, and
    `hover` becomes `Option<OrientedBox>`. The selection uses the §3 D3 rule.
  - The clip chain from §4.4 is in place.
  - Resize handles stay where M0 computes them (on the selection AABB) until node C. Only the OUTLINE is oriented
    in B2.
- **After node C.**
  - `Overlay` gains `rotate_zones: Vec<Point>` (the 4 oriented corners).
  - `handles` are positioned on the oriented box.
- **After node D2.** `Overlay` gains `marquee: Option<Rect>`.

### 5.3 Commands (all document commands, undoable, default-deny gate)

| Command (JSON) | Semantics | Errors |
|---|---|---|
| `update_node{id, patch:{rotation}}` | Rotates about the node's own centre; `x, y` are unchanged | `Locked` (node or ancestor), `Validation{rotation}` |
| `rotate_nodes{ids, by, pivot?:{x,y}}` | Takes `top_level(ids)` (`document.rs:128`). Each member rotates by `by` degrees about `pivot` (world). The default pivot is the centre of the union of the members' `world_aabb`. Each member's centre orbits the pivot; it gets `rotation += by`, and its new `x, y` are computed through `world(parent)⁻¹`. | `NotFound`, `Locked`, `Validation{by}` (non-finite) |
| `move_nodes{…, preserve_world:true}` | Becomes rotation-aware (§4.1) | as M0 |
| `group_nodes{ids, id?, name?}` | Takes `top_level(ids)`. Any locked member, or a member with a locked ancestor, rejects the whole command with `Locked`; UI and menu batches remove locked nodes from the selection before dispatching. The group is created in the parent of the **frontmost** member (painter order), at that member's index. Members move in with rotation-aware `preserve_world`, keeping their relative z-order. Group rotation is 0, and pass 2 fits it. The new id is in `created_ids`. Selection is not changed; UI batches add `set_selection`. | `Validation{ids}` (empty), `Locked`, `DuplicateId`, `InvalidParent` |
| `ungroup_nodes{ids}` | Each id must be a group. Its children move to the group's parent at the group's index, in order. Their local transform becomes `local(group)∘local(child)`, which is exact because it is rigid. The group's opacity multiplies into each child, and a hidden group hides its children. The group id is retired, and `changed_ids` lists the children. | `Validation{ids}` (not a group), `Locked` |
| `align_nodes{ids, align: left\|center\|right\|top\|middle\|bottom, to?: selection\|parent}` | Uses `world_aabb`. The default `to` is `selection` when there are ≥ 2 top-level members and `parent` for 1. `parent` means the parent's world AABB. The world delta on one axis goes into each member's parent space through `world(parent)⁻¹` (linear part), so a rotated parent gives a diagonal local delta, which is correct. | `Validation{to}` (`parent` for a root), `Validation{ids}` (empty) |
| `distribute_nodes{ids, axis: horizontal\|vertical, spacing?}` | Needs ≥ 3 members, or ≥ 2 with `spacing`. Members are ordered by `world_aabb` centre on the axis, with ties broken by painter order. Without `spacing`, the first and last stay put and the gaps between AABBs equalise. With `spacing`, members pack from the first one. | `Validation{ids}` |

These are not new commands:
- The marquee is input only. Agents use `set_selection` or `simulate_input`.
- Select All is lowered to `set_selection{ids}`: the siblings of the first selected node, or the roots when nothing
  is selected, minus hidden and locked nodes.

### 5.4 Tool machine and interaction (`crates/kyanbasu-core/src/tools.rs`)

1. **Rotate zones.** Each zone is a quarter-annulus outside a corner of the oriented selection box, from 4 to
   16 view px from the corner. Resize handles win within 5 px (the M0 rule, `snapshot.rs:464`). The cursor is
   `CursorKind::Rotate`, mapped to `Cursor::Grab` on hover and `Grabbing` while dragging in
   `ext/kyanbasu-native/src/canvas.rs`.
2. **Rotate drag.**
   - `Action::Rotate{targets: Vec<{id, centre_world, rotation, parent_inv}>, pivot, start_angle}` opens the gesture
     "Rotate", which produces one undo entry. It emits `update_node{x, y, rotation}` per target.
   - The angle is `θ' = θ₀ + atan2(p − pivot) − atan2(p₀ − pivot)`.
   - The pivot is the oriented box centre (single node) or the selection box centre (multi).
   - Shift snaps the absolute angle (single) or the delta (multi) to 15°.
3. **Resizing a rotated single node.**
   - Project the world pointer delta onto the node's local axes using the inverse linear part.
   - Apply M0's `resized()` (`tools.rs:492`) in local space.
   - Then solve for `x, y` so the anchor stays fixed in parent space. The anchor is the opposite handle, or the
     centre with Alt.
   - Resize cursors pick the nearest of the 4 resize cursors after rotating the handle direction.
4. **Multi-selection resize with rotated members.**
   - A uniform scale (Shift, or sx == sy) is exact.
   - A member whose rotation relative to the box is a multiple of 90° is exact (sx/sy swap at 90° and 270°).
   - Otherwise the result is approximate:
     - centres follow the affine scale exactly;
     - `w' = w·hypot(sx·cosφ, sy·sinφ)` and `h' = h·hypot(sx·sinφ, sy·cosφ)`, where φ is the member angle
       relative to the box;
     - rotation is unchanged, so there is no skew.
   - This is documented in `docs/agent-api.md`.
5. **Marquee.**
   - `Action::Marquee{start (world), base: Vec<NodeId>, additive}` opens the gesture **"Select"** (§3 D6).
   - **Start rule.**
     - A Select-tool press that misses everything starts a marquee.
     - So does a press on the body of an **unselected root frame that has children**, followed by a drag of ≥ 2 px
       (Figma-like [U]; §12 U6).
     - A click without a drag still selects the frame. A selected frame still moves when dragged.
   - Each move emits `set_selection{ids: base ∪ hits, mode: replace}`. The overlay draws `marquee` as a 1 px outline
     plus a 10 % accent fill.
   - **Candidates.**
     - Roots are candidates.
     - A root frame is a candidate itself only when the marquee fully contains its AABB; otherwise its direct
       children are candidates.
     - Groups are candidates as units.
     - Hidden and locked nodes are excluded.
   - **Hit rule.** The marquee AABB against the member's oriented box, by SAT on 4 axes. Ellipse and text use their
     box.
   - Shift makes the marquee additive, with `base` = the current selection.
   - Escape or PointerCancel restores `base` (`CancelGesture`).
   - A marquee never creates an undo entry.
   - The cost (`acquire` busy during a marquee) is documented.
   - The viewer gets **no marquee** in M1a. `InputState` is singular and owned by the controller, so `lower_view`
     keeps click-select and Shift-toggle.
6. **Group hit promotion** (`Scene::hit`).
   - A click hits the deepest item, then promotes it to the outermost group ancestor that is not *entered*. A group
     is entered only when a strict descendant is selected (`2e27a83`, accepted clarification so §5.4.6 and §5.4.7 agree). Selecting the group itself keeps it draggable as a unit.
   - A double-click (clicks == 2) enters one level.
   - Cmd+click selects the deepest node.
   - Frames are not promoted (the M0 behaviour).
   - Agent `hit_test{deep:true}` skips promotion.
7. **Multi-node transforms.**
   - Move, resize and rotate act on `top_level(selection)` minus locked nodes (N8 rule).
   - A group is resized by scaling its descendants. Their world state is frozen at press, and the policy in item 4
     applies. Nested groups fit at commit.
   - The group box stays stale during the gesture, which is safe by §4.3.
8. **Keys.**
   - Menu accelerators: **Cmd+G** (group) and **Shift+Cmd+G** (ungroup). These do not conflict with text fields.
   - **Canvas-only** shortcuts:
     - Cmd+A (select all);
     - Alt+A, Alt+D, Alt+W, Alt+S, Alt+H, Alt+V (align left, right, top, bottom, horizontal centre, vertical centre);
     - Alt+Shift+H and Alt+Shift+V (distribute).
   - The canvas-only shortcuts must not steal Select All or "å" from inspector fields. The modifier filter at
     `tools.rs:236` is relaxed for exactly these combos, and `canvas.rs` `capture_keys` gets them [U: confirm that
     the nsh `Keystroke` parse covers alt and meta].
   - Arrange menu items for align, distribute and select-all carry no accelerator.

### 5.5 Rendering (M1a)

- `Instance.xform` and `Instance.clip`, plus the `clips` storage buffer (§4.4, §4.5).
- The `OUTLINE` and handle overlay instances use the oriented selection.
- A new `MARQUEE` instance kind draws the fill and outline.
- Groups emit no instances. Their children inherit opacity, transform, clip, visibility and lock. Group opacity
  multiplies into its children, as frames do in M0. Isolation is M1c (§12 U5).
- Export: `Region::Node` keeps using `bounds`, which is now the rotated AABB (`offscreen.rs:80-87`). The PNG is
  axis-aligned and contains the whole rotated node. Exact visual bounds come in M1c.

### 5.6 UI entry points (TSX)

- **Inspector** (`src/panels/Inspector.tsx`).
  - A `Rotation` numeric field in the Layout section, next to X/Y/W/H. Typing commits `update_node`; scrubbing, if
    supported, runs inside the gesture "Rotate", as the opacity scrub does.
  - An Arrange row:
    - 6 align buttons (enabled for ≥ 1 selected; one node aligns to its parent);
    - 2 distribute buttons (enabled for ≥ 3);
    - Group (≥ 1) and Ungroup (any selected group).
  - If `src/ui/Icon.tsx` lacks an icon, use a text label.
  - Everything is disabled on `!canEdit()`.
- **Menu** (`src/store/menu.ts`), a new **Arrange** menu:
  - Group (cmd+g) and Ungroup (cmd+shift+g);
  - Align ×6 and Distribute ×2;
  - Rotate 90° CW and Rotate 90° CCW (`rotate_nodes` by ±90);
  - each `disabled: !canEdit() || <too few>`.
  - The Edit menu gains Select All without an accelerator.
- **Layers** (`src/panels/Layers.tsx`). Group rows have an icon and expand like frames (`SetLayerExpanded`
  generalised). The existing click and toggle selection stays.
- **Canvas.** Rotate zones, rotated resize, marquee, group promotion and double-click enter.

### 5.7 MCP, CLI and `docs/agent-api.md`

- **No new tools.**
  - New commands come through `dispatch` (schemars).
  - `get_node` and `query_nodes` return `rotation`, `world_rotation`, `world_transform`, `corners` and
    `kind:"group"`.
  - `hit_test` returns `rotate` and accepts `deep`.
- **`docs/agent-api.md`** additions:
  - the transform definition with a worked rotated-card example;
  - the normalisation range;
  - shadow offset in local space;
  - the multi-resize approximation;
  - group fit and empty-group deletion;
  - align and distribute semantics;
  - marquee as input only (busy during a marquee);
  - the error kinds;
  - an example batch (rotated card plus `group_nodes` plus `align_nodes`) and the CLI form.

### 5.8 Tests (M1a)

- **Core engine** (`crates/kyanbasu-core/tests/engine.rs`):
  - the fixture round trip (§4.6), and rejection of version 99;
  - `rotation` NaN or inf is rejected; 450 stores 90; −180 stores 180;
  - world corners of a rotated child in a rotated frame match the closed form;
  - `move_nodes preserve_world` round trip within 1e-9;
  - `group_nodes` and `ungroup_nodes` preserve every member's world corners (proptest over random rigid
    transforms), and undo/redo restore ptr-equal documents;
  - group fit is idempotent;
  - an empty group is deleted in the same transaction, and this is undoable;
  - align and distribute on rotated members use AABBs; a rotated parent gives a diagonal local delta;
  - the gate triple for every new command (§4.8);
  - the undo proptest is extended with rotate, group, ungroup, align, reparent, duplicate and gesture cancel
    (closing the §7 coverage gap in `architecture.md`).
- **Core input** (`tests/input.rs`):
  - hovering a rotate zone reports the handle; a Shift drag snaps to 15°; one "Rotate" undo entry;
  - resizing a 30° rect keeps the opposite corner fixed;
  - marquee:
    - selects nodes whose OBB intersects (OBB misses while its AABB hits → not selected);
    - Shift adds;
    - the gesture is "Select" with no undo entry;
    - `acquire` during it → busy;
    - Escape restores;
    - a lost pointer-up followed by a fresh press restarts;
  - dragging a child inside a group fits the group at commit, the entry contains child and group, and siblings keep
    their world corners;
  - `group_nodes` + `align_nodes` in one batch equals two batches;
  - AutoWidth text (pass 0): the stored width equals the laid-out width, and the pivot is on the laid-out centre;
  - click, double-click and Cmd+click on a node inside a group;
  - hit-test respects a rotated, rounded clip;
  - a viewer press is click-select only.
- **Render** (`crates/kyanbasu-render`, offscreen tests):
  - a 45° rect: exact interior, an AA ramp along the diagonal, transparent corners;
  - a rotated frame clips its child;
  - a rounded frame clips at the corner;
  - rotated text ink lies inside its oriented box;
  - the shadow offset rotates;
  - Bgra and Rgba at scales 1, 1.6 and 2 (the M0 matrix).
- **Agent e2e** (`crates/kyanbasu-agent/tests/e2e.rs`):
  - dispatch a rotated card, `group_nodes` and `align_nodes`;
  - `get_node` corners;
  - `bounds` at rotation 0 equals the M0 value;
  - `export_png` of a rotated node has the AABB size;
  - `tools/list` contains the new commands.
- **`nsh test`** (`App.test.tsx`):
  - the rotation field dispatches;
  - the Arrange buttons and menu items dispatch;
  - all are disabled while an agent controls.

### 5.9 Remaining M0 debt folded into M1a (node A)

These are still open in `docs/architecture.md` §7 and `docs/reviews/m0-review.md`:

- **N5.** The demo frame is dispatched as `Origin::Ui` (`ext/kyanbasu-native/src/lib.rs:42`), so a launch starts
  dirty and Cmd+Z deletes the demo.
  - Fix: build the session with the demo as its initial document, or dispatch the demo and then reset history and
    the saved token. Do not add a second mutation path.
  - The demo must be present, the document not dirty, and the undo stack empty.
  - `demo_is_shared_across_mounts` stays green. Test this in the native crate or core.
- **N6.** The `dispatch_labeled` doc says `expected_rev` checks document edits only, but the code checks every
  batch. Fix the doc to match the code, which `architecture.md` §7 already describes as intended.
- **N9.** Shape batches inherit the last glyph atlas page (`crates/kyanbasu-render/src/stream.rs:130`). Shape-only
  batches must not split or rebind on page changes. Add a stream unit test.
- **Coverage gap.** The undo proptest omits reparent, duplicate and gesture cancel. Add them now, with M0 commands
  only. B1 and D1 extend it further.

---

## 6. M1b decisions (vector paths, pen, dashes, booleans, inline text)

- **Schema v3.**
  - `NodeKind::Path{ path: String, fill_rule: nonzero|evenodd }`. `path` is a canonical absolute SVG `d` (M, L, C,
    Q, Z) in node-local points (D13), validated by `kurbo::BezPath::from_svg` (finite, non-degenerate).
  - The node box is refit to the path bounds by a normalize pass (the reserved pass 3), and resizing the box scales
    the path.
  - `get_node` returns `path` as-is.
  - `Stroke` gains:
    - `dash: Vec<f32>` (≤ 16 entries, ≥ 0, sum ≥ 0.1; empty means solid);
    - `dash_offset`;
    - `cap: butt|round|square` (default butt);
    - `join: miter|round|bevel`;
    - `miter_limit` (4).
  - Round and square caps eat dash gaps when gap ≤ width (carbon [V scratch]). Document this.
- **Commands.**
  - `create_node{kind:"path"}`.
  - `edit_path{id, ops:[insert|move|set_handles|delete|close]}`, addressing `(subpath, index)`.
  - `boolean_nodes{ids, op: union|subtract|intersect|exclude, id?}` is destructive (D12):
    - subtract = the bottom-most operand minus the union of the others;
    - operands are converted to `BezPath` in the target parent's space;
    - errors are `Validation{path:"boolean"}`, never a panic.
  - `flatten_nodes{ids}` converts a rect or ellipse to a path.
- **Pen tool** (`Tool::Pen`, key P).
  - Click adds a corner; dragging pulls symmetric handles; Alt breaks symmetry; clicking the first anchor closes;
    Enter or Escape finishes.
  - **Each anchor is its own dispatch and undo entry ("Add point")**, with the draft in `InputState.pen`. A pen
    session never holds a gesture, so it cannot block `acquire` for minutes.
  - Double-clicking a path enters point editing. Dragging an anchor runs inside the gesture "Edit path".
- **Hit-testing.**
  - Fill: winding according to the fill rule, in local space.
  - Stroke: distance ≤ width/2 + 3 view px.
- **Rendering.** lyon plus 4× MSAA (§4.5, D11). The first M1b render node pixel-tests:
  - an even-odd hole;
  - a crescent;
  - dash alternation;
  - a rotated, clipped path interleaved with SDF shapes.
- **Inline text** (§4.7).
  - The **first M1b node is a spike on the real Canvas**. It checks:
    1. that the hidden sink sits above `gpu_view` and receives focus without breaking `capture_keys`;
    2. Japanese and Chinese composition events;
    3. that the candidate window follows the sink frame;
    4. that blur aborts composition;
    5. that `nsh test` can drive the sink.
  - Fallback: a visible native field overlay, unrotated only (opus option B).
  - Rendering uses parley `PlainEditor` selection and caret geometry transformed by the node's world transform into
    overlay instances.
- **Acceptance.**
  - The four gates.
  - Lockdiff within U3.
  - Path, pen and boolean undo, UI, MCP and docs.
  - Latin and Japanese inline edits with one undo entry each.
  - `acquire` commits an idle edit and returns busy during composition; Stop cancels an agent edit.
  - Live smoke with real IME input.

**M1b as-built deviations and M1c baseline (`fe73904`).**
- **Headless IME spike (`4d71cdd`):** Because the host display is locked, the §6 IME spike ran headlessly via `tests/ImeProbe.tsx` and `tests/ImeProbe.test.tsx` on `nsh 0.10.1`, proving opacity-0 `<Input>` focus over `<Canvas>`, marked/commit/blur callback delivery, and `<Canvas>` `P` key-capture restoration after blur. Live AppKit IME candidate-window placement, native arrow selection movement (not synthesized by `nsh-testing 0.10.1` headless keyboard emulation), and real Japanese/Chinese candidate commit ordering remain `[U]` and are tracked in [reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md).
- **Radial gradients included in v3 (`2b250ec`):** `Paint::RadialGradient { from, to, stops }` and `PaintEdit::FillMode { mode: Radial }` landed alongside linear gradients in schema v3, Inspector `Fill`, and `scene.wgsl`.
- **Primitive vs path stroke rendering (§4.5):** Solid strokes on `Frame`, `Rectangle` and `Ellipse` stay on the analytic SDF fast path (`Inside`/`Center`/`Outside` alignment; `StrokeJoin` does not apply). Primitives with non-empty `Stroke.dash` draw their fill via SDF and tessellate a centered dashed stroke mesh via `lyon_tessellation`. All `Path` strokes tessellate centered with `miter_limit` clamped to `>= 1.0`. `Path` drop shadows are stored in the model (`model.rs:567`) and skipped by `stream.rs:210` until M1c's mask+blur pass.
- **Normalize pass order (§4.3):** Pass 3 (`path::refit`) runs on `Path` leaves *before* pass 2 (group fit) inside `Document::normalize` (`document.rs:184-195`) so enclosing groups fit refitted path bounds in one pass.
- **Pen first-anchor undo (`e68cef6`):** Because a single-anchor SVG path is degenerate, the first Pen click pushes an editor-only `Entry::draft_only()` `"Add point"` history step storing `Pen` draft state without altering the document or dirty token; the second click allocates a fresh UUID and dispatches `CreateNode`. Traversing that first entry after leaving `Tool::Pen` is a document no-op.
- **Inline sink keying and marked offsets (§4.7, `fe73904`):** `<App>` keys `<InlineSink>` by active node ID (`<Each of={...} key={id => id}>`) so direct node-to-node edit transitions remount and focus a fresh sink while isolating late `onBlur` events. `Kyanbasu::text_input` ignores host `onSelectionChange` offsets while `composition.is_some()`, and sets `Composition.cursor` to `text.chars().count()` because `nsh` `onCompositionChange` reports `{ text }` without an internal preedit caret index. `get_editor_state` exposes `text_edit` as `{node, origin, anchor, caret, composition, created_empty}` (`base` skipped).
- **What M1c starts from:**
  - `main` after M1b closeout (code at `fe73904`, `../acp-universe` at `06f8428`), schema `CURRENT_VERSION = 3` (`file.rs`), and committed migration fixtures `m0-v1.kyan` and `m1a-v2.kyan`. The first M1c schema step must capture `crates/kyanbasu-core/tests/fixtures/m1b-v3.kyan` **before** bumping to v4 (covering `Path` with `evenodd`, dashed/capped/joined strokes, `RadialGradient`, boolean output, rotated group/clip, and retired tombstones).
  - Both `Cargo.lock` files frozen at `6c5f184` (`419` root / `394` native entries, single `wgpu 30.0.2`). M1c adds only `zune-jpeg =0.5.17` (`+ zune-core 0.5.5`), reusing already-locked `png 0.18.1`, `sha2 0.11.3`, and `base64 0.23.1` per §4.11 and §12 U1/U2, audited with `lockdiff.py` against `6c5f184`.
  - `kyanbasu-render` already has an explicit shared `PipelineLayout` (`single` 1×, `multi` 4×, `path` 4×), conditional pooled 4× MSAA (`has_paths`), `Weak<Node>`-guarded `(NodeId, rev)` `Meshes` cache, 8-level analytic `ClipGpu` storage buffer, and non-cached preedit glyph projection. M1c layers the `T_scene` intermediate/backdrop pass graph, separable Gaussian blur (`layer_blur`, `background_blur`), rasterized mask+blur shadows for `Text`, `Path` and image fills (lifting `model.rs:569` text shadow rejection and `stream.rs:210` `!path` shadow skip), isolated group/frame opacity (§12 U5), `visual_bounds` export cropping, and content-addressed `ImageStore` + `Paint::Image` + `import_image` (with the `AgentKind::Acp` `path` -> `user_only` guard).

## 7. M1c decisions (effects, images)

- **Schema v4.**
  - `shadow` is allowed on every kind; the `model.rs:416` text ban is lifted.
  - `layer_blur` and `background_blur` are `Option<Blur{radius: f32 (0..=256), visible: bool}>`.
  - `background_blur` is rejected on groups.
  - `Paint::Image{image:"sha256:<hex>", scale_mode: fill|fit|crop|tile, transform?: [f64;6], opacity}`.
- **Rendering** (§4.5 M1c).
  - Rect and ellipse shadows keep the analytic fast path.
  - Text, path and image shadows: coverage → layer → blur → tint → composite before the node.
  - Background blur: end the pass at the item, crop-copy `T_scene` (AABB + 3σ), blur, composite through the node's
    rotated SDF or path mask, then draw the node.
  - Group and frame opacity isolation as decided in U5.
  - `visual_bounds` (stroke, shadow `|offset| + 3σ + spread`, blur 3σ) drives export crop.
- **Images.**
  - The `ImageStore` is shared with the renderer like `FontRegistry`, keyed by hash.
  - It holds the original bytes and decoded premultiplied RGBA8.
  - A successful save prunes the store to references in the current document, undo/redo stacks and active
    gesture or text-edit bases. Viewer saves during agent control skip pruning to protect pending imports.
    The file embeds only blobs referenced by the saved document. History stays in memory.
  - `history::Entry` is unchanged.
  - GPU textures upload lazily, with mipmaps generated by a blit chain, LRU eviction, and downscaling above the max
    texture size.
  - **`import_image{data?: base64, path?, name?, parent?, x?, y?}`** is the only new MCP tool and CLI subcommand.
    - Decoding happens outside the lock.
    - It returns `{image, width, height, node_id}` and creates a Rectangle with an image fill.
    - Control is required.
    - **Panel agents (`AgentKind::Acp`) passing `path` get `user_only`.** This matches the panel file rule and stops
      prompt-injected file reads.
    - Size caps: 32 MiB and 8192² per image.
  - Formats per U2: PNG and JPEG by default; anything else returns `Validation{path:"image.format"}`.
  - Storage per U1.
- **UI.**
  - Insert → Image… (native open panel).
  - Inspector image paint controls (scale mode, replace).
  - Inspector Effects section (layer blur, background blur, shadow on text).
  - Paste and Finder drop are [U]. The picker and MCP are the guaranteed entry points.
- **Acceptance.**
  - Pixel tests: blur falloff with premultiplied `rgb ≤ a`; background blur leaks nothing outside a rotated rounded
    mask; text shadow offset; image fit, fill and tile.
  - Import → save → reopen in the chosen format.
  - GC keeps images that undo still references.
  - The panel path guard test.

**M1c as-built deviations and M1d baseline (`bc56356`).**
- **`Op` stream representation and frosted-glass shadow exclusion (§4.5, §7, `3e19df1`, `bc56356`):** `Stream::build` compiles `Op = Draw(Range) | Push { bounds, opacity, radius, clip } | Pop { exclude } | Backdrop { bounds, radius, mask, opacity } | Shadow { bounds, shadow, mask, clip }`, adding explicit `Op::Shadow` for rasterized text/path/image shadows and `exclude: Option<Range<usize>>` on `Op::Pop`. When a node combines `background_blur` with an analytic or rasterized `shadow`, `Op::Backdrop` samples the parent before the node's isolated/shadow layer opens and `Op::Pop { exclude: Some(mask) }` multiplies the shadow layer by `1.0 - mask.a` (`effects.wgsl:73`), keeping drop shadows strictly exterior to frosted glass.
- **Multi-image leaf opacity isolation (`11a857a`):** Because bind group 1 holds one texture per draw call (glyph atlas or one `Image` mip chain), nodes stacking `> 1` `Paint::Image` across `fills` and `stroke.paint` split across consecutive draw batches and open an `Op::Push` isolation layer when `node.opacity < 1.0`, matching U5 container isolation.
- **Oversized layer downsampling, backdrop tiling, and odd-edge clamping (§4.5, §11 R13, `3e19df1`, `bc56356`):** Layer and shadow `Area`s step by `2^k` so `max(w, h) / step <= 2048` (bucketed to multiples of 16 px) inside a `384 MiB` texture pool trimmed after 2 unused frames (`ErrorFilter::OutOfMemory` fallback to raw `Op::Draw`), while `Op::Backdrop` renders native-resolution coverage masks in `<= 2048×2048` tiles to keep crisp glass borders across tile seams. Downsampling passes when `σ_px / step > 16` (or `|spread_px| / step > 64`) propagate `clamp = true` for `Op::Backdrop` (`bc56356`) so odd-sized intermediate surfaces preserve opaque edge alpha.
- **Centered mesh strokes in `visual_bounds` (`bc56356`):** Because `lyon_tessellation` strokes `Path` nodes and dashed primitives centered on the outline regardless of `StrokeAlign`, `effect_bounds` (`snapshot.rs:215-230`) expands their `visual_bounds` by `width / 2` (multiplied by `miter_limit.max(1.0)` when `join == Miter`) even when `align == Inside`.
- **Document-only `.kyan` image embedding, viewer-safe save GC, and snapshot pinning (§7, `7afe402`, `bc56356`):** `Document::save` embeds only `sha256:<hex>` blobs referenced by `self.nodes` (omitting deleted undo-only images from disk), while non-viewer `Command::Save` prunes `Session.images` to hashes referenced by `draft.version`, `draft.gesture_start`, `draft.state.text_edit` base, `editor.undo`, and `editor.redo` (viewer saves during agent control skip pruning so in-flight agent imports cannot be evicted). `RenderSnapshot` pins `Arc<HashMap<String, Arc<ImageData>>>` for the current display list so renders stay lock-free across save-time GC.
- **Codec validation detail and JSON-RPC line limits (`7afe402`, `1dc6638`):** Indexed-color PNGs and JPEG headers exceeding `8192` px per side fail inside the decoders before pixel allocation as `Validation { path: "image.data" }` (PNG headers outside `1..=8192` return `Validation { path: "image.dimensions" }`). `rmcp` `AsyncRwTransport` max line length is raised to `44 MiB` on server sockets and `96 MiB` on the CLI client to carry 32 MiB base64 imports and 4096² PNG exports.
- **What M1d starts from:**
  - `main` after M1c closeout (code at `bc56356`, `../acp-universe` at `06f8428`), schema `CURRENT_VERSION = 4` (`file.rs`), and committed migration fixtures `m0-v1.kyan`, `m1a-v2.kyan`, and `m1b-v3.kyan`. The first M1d schema step must capture `crates/kyanbasu-core/tests/fixtures/m1c-v4.kyan` **before** bumping to v5 (covering embedded base64 PNG/JPEG `images`, `Paint::Image` scale modes/transforms/opacity, `layer_blur`, `background_blur`, text and path `shadow`, isolated `Group`/`Frame` opacity `< 1`, plus earlier path/group/rotation/retired features).
  - Both `Cargo.lock` files frozen at `7afe402` (`421` root / `396` native entries, single `wgpu 30.0.2`). Per §4.11, M1d adds **zero** new crates (own Figma-subset auto-layout engine and materialized components in `kyanbasu-core`), so both `Cargo.lock` files must remain byte-identical to `7afe402` across all of M1d.
  - `Document::normalize` (`document.rs`) currently runs pass 0 (auto-sized text), pass 3 (`path::refit`), and pass 2 (bottom-up group fit + empty-group retirement). M1d inserts pass 1 (auto layout) and pass 4 (materialized component instance sync), extends the containers API (`children()`, `children_mut()`, `accepts_child()`) to `NodeKind::Instance`, ensures instance fill/stroke overrides participate in `Node::image_refs` and save-time `ImageStore` GC, and enforces §12 U7 (`Validation { path: "component" }` when deleting a main component that still has live instances).

## 8. M1d decisions (auto layout, components)

- **Auto layout (v5).**
  - Frame field `layout: Option<AutoLayout{direction: horizontal|vertical, gap, padding [t,r,b,l],
    primary_align: start|center|end|space_between, counter_align: start|center|end, wrap, counter_gap}>`.
  - Child fields:
    - `layout_sizing{horizontal, vertical: fixed|hug|fill}` (hug is valid on layout frames and text);
    - `layout_positioning: auto|absolute`;
    - min and max width and height.
  - Engine: `crates/kyanbasu-core/src/layout.rs` runs as normalize pass 1. It measures bottom-up (hug, using text via
    `Measure`), arranges top-down (fill), and writes results into nodes (D18).
  - Rotated children are laid out by their AABB.
  - A `hug` parent with a `fill` child measures that child at its stored or intrinsic size.
  - `update_node{x|y}` on an auto child → `Validation{path:"x"}`, message "managed by auto layout". Canvas drag
    reorders, with an insertion-bar overlay.
  - Resizing a hug or fill axis switches that axis to fixed.
  - Layout settles at gesture commit. Scene geometry respects fill allocations and text size limits.
    A line with zero geometric extent keeps its allocated box on that axis.
- **Components (v5)**, materialised (D17).
  - `Frame.component: Option<ComponentDef{description}>` marks a main component.
  - `NodeKind::Instance{component, children, clip_content, overrides}`, where `overrides` maps a source id to a set
    of fields.
  - Instance descendants are real nodes with `source: Option<NodeId>`.
  - Pass 4 re-syncs instances of changed mains: the structure follows the main, and non-overridden fields copy
    from the source.
  - `update_node` on an instance descendant records an override.
  - Sync skips incompatible corner radii and converts unsupported hug axes to fixed.
    Dragging an in-flow instance descendant selects it without entering reorder mode.
    Creation tools skip materialized frames when choosing a parent.
    A local size limit temporarily clamps a conflicting inherited limit.
    Pass 4 preserves unchanged ancestor and sibling Arcs after reflow.
  - Structural edits inside an instance → `Validation{path:"instance"}`.
  - Component cycles are rejected.
  - Deleting a main with live instances is rejected (D19, U7).
  - Commands: `create_component{ids, id?, name?}`, `create_instance{component, parent?, index?, x, y, id?}`,
    `detach_instance{ids}`, `reset_overrides{ids, fields?}`.
  - UI:
    - Layers icons;
    - Create Component (Opt+Cmd+K [U]);
    - Go to Main, Detach, Reset;
    - a simple component list.
- **Acceptance.**
  - Layout fixtures: hug, fill, space-between, wrap, absolute, text reflow, nested hug-in-fill, undo.
  - Component propagation, override survival, reset, detach, delete guard, gate on all commands.
  - The 10k budget measured, with the virtual-expansion fallback decision recorded.

**M1d as-built deviations, 10k performance verdict, and post-M1 live verification baseline (`b0f80a5`).**
- **Normalize pass execution and `settle` loop (§4.3, `document.rs:174-201`, `components.rs:456-624`):** `Document::normalize_checked` runs `settle` — pass 3 (`path::refit`), pass 0 (`layout::measure_leaves` for auto-sized/constrained text and leaf bounds), then bounded iterations (`0..=MAX_DEPTH`) of pass 1 (`layout::run`, up to `max_depth + 3` bottom-up/top-down waves) and pass 2 (`fit_groups`, preserving allocated `Fill` axes on groups in flow via `layout::intrinsic_size`) — followed by pass 4 (`sync_instances`). Pass 4 flushes `settle` mid-walk whenever an enclosing main depends on an unsettled nested instance, runs a final `settle`, and restores pre-settle `Arc<Node>` pointers (`b0f80a5`) across touched root subtrees for any node whose final `(parent, props)` match its pre-sync state so second-pass `normalize` stays `Arc::ptr_eq` idempotent.
- **Canvas flow reorder, drag-out, and creation parent filter (§8, `tools.rs:554-560,728-750`, `snapshot.rs:788`):** Flow-child pointer drags update only `Overlay.insertion_bar` (rendered as an accent `STEM` line in the 1× overlay pass) without mid-gesture document mutation and dispatch `MoveNodes` on release; releasing outside the layout frame's local bounds detaches the child to the document root with `preserve_world: true` plus the world drag delta. Dragging an in-flow instance descendant selects it without starting a reorder (`0c3b5f7`), and `Scene::frame_at` requires `item.node.source.is_none()` (`b0f80a5`) so creation tools skip materialized frames inside instances.
- **Component description patch, outer-owner overrides, and replay guards (§8, `model.rs:483,664`, `components.rs:12-78,299-354`):** `create_component` adds optional `description`, and `NodePatch` adds main-only `component_description`. Overrides live on the outermost owning `Instance` keyed by immediate main source ID (distinguishing repeated nested instances inside one main) and rebase onto preserved inner instances when the outer instance is detached (`session.rs` settles preceding same-batch edits before `DetachInstance`). Replay skips `CornerRadius` after main `Rectangle -> Path` flatten, converts unsupported `Hug` to `Fixed` after layout removal (`0c3b5f7`), and clamps conflicting inherited `min_*`/`max_*` bounds to single-sided local overrides (`b0f80a5`). `Instance` containers also participate in `stream.rs` isolated opacity when `opacity < 1.0`.
- **10k performance measurement and R12 decision (§3 D17, §4.10, §11 R12, `snapshot.rs:968-1078`):** Measured in `--release` on Apple M4 Max over 51 samples (`1` main frame + `99` rectangle children + `99` materialized instances = `10,000` nodes): `Scene::build` is `1.789 ms` median (`1.890 ms` p95) at `f67b020` and `1.441–1.615 ms` median (`1.499–2.079 ms` p95) on `b0f80a5` (plain 10k rectangle control `1.268–1.436 ms`), **meeting** the `<= 2.0 ms` §4.10 scene rebuild budget. Isolated 99-copy fan-out `normalize` is `1.673 ms` median at `f67b020` and `2.612–2.701 ms` median on `b0f80a5` with pre-settle subtree `Arc` capture (`Session::dispatch` `5.714–6.661 ms` median), exceeding the `<= 0.5 ms` typical per-command target at 99-copy 10k fan-out. **Decision:** keep materialized instances for M1d — virtual expansion is not required for the `<= 2 ms` scene budget — and leave R12 open for high fan-out main edits (guarding subtree `Arc` capture to layout/group trees and adding incremental dirty-source indexing before considering any representation change).
- **Non-blocking polish notes from Round 3 review:** (1) `boolean_nodes` with a `Hug` layout `Frame` as primary operand retains `SizingMode::Hug` on the resulting `Path` and fails at `Validation { path: "layout_sizing" }`; (2) detaching an inner instance inside an outer main drops `Layout`/`ClipContent` overrides on outer instances; (3) Inspector `Radius` and `Auto Layout` sections currently check `kind === "frame"` (not `"instance"`), and `eligibleComponent()` disables promoting a standalone instance root directly into a new component; (4) multi-node `align_nodes`/`distribute_nodes`/`rotate_nodes` on flow children inside instances can record a no-op `X`/`Y` override key before pass 1 resets positions, and handle-resizing a `Fill` `Group` leaves the group's `layout_sizing` at `Fill`.
- **Post-M1 live verification baseline and final sign-off (`789b345`):** All four M1 phases (`2e27a83`, `fe73904`, `bc56356`, `b0f80a5`) passed headless QA at `768ae88`, followed by the unlocked macOS desktop verification, six live fixes (`3af2cce`, `f73232d`, `789b345`), independent live re-verification, and adversarial review approval recorded in [architecture.md §12](architecture.md#12-post-m1-live-desktop-gui-verification-fixes-and-sign-off-789b345) and [reviews/m1-deferred-live-verify.md](reviews/m1-deferred-live-verify.md).

---

## 9. Phase plan

| Phase | Scope | Depends on | Acceptance |
|---|---|---|---|
| **M1a** (complete at `2e27a83`; live-verified through `789b345`) | §5 in full: rotation on all kinds, own `Affine`, normalize (passes 0 and 2), clip chain, oriented selection and rotate zones, rotated resize, Group, group/ungroup/align/distribute, marquee, group promotion, Arrange UI, schema v2, migration chain, M0 fixture, plus the M0 debt in §5.9 | M0 leftovers N3/N4/N7/N8 and the Codex posture fix (done, `3de74c2`, `213d550`) | All §5.8 headless tests and four gates passed at `2e27a83`. Lockfiles byte-identical to `ffda8f5`. `docs/agent-api.md` and `docs/architecture.md` updated. Initial live smoke (`docs/reviews/m1a-smoke.md`, blocked by host display lock) resolved in the post-M1 live session (`3af2cce`..`789b345`, `docs/reviews/m1-live-verify-ab.md`). |
| **M1b** (complete at `fe73904`; live-verified through `789b345`) | §6. Headless IME spike (`ImeProbe`), paths, pen, point edit, dashes/caps/joins on all kinds, radial gradients, destructive booleans, `flatten_nodes`, lyon + conditional 4× MSAA, inline text editing + IME sink, schema v3 + `m1a-v2.kyan` | M1a transform, normalize, clip chain; U3 and U4 answered | All §6 headless tests and four gates passed at `fe73904` (114 workspace tests + `client`, 22 Metal render tests, 3 native, `nsh check` clean, `nsh test` 18/18). Lockdiff in `6c5f184` strictly within U3 and frozen thereafter. Live macOS GUI and Simplified Chinese Pinyin AppKit IME verification and fixes landed in `3af2cce` and `789b345` (`docs/reviews/m1-live-verify-ab.md`). |
| **M1c** (complete at `bc56356`; live-verified through `789b345`) | §7: layer graph & pooled `T_scene`, layer and masked background blur, shadows on text, paths and images, opacity isolation (U5), `visual_bounds` export crop, `ImageStore` & embedded base64 PNG/JPEG (U1/U2) with save-time GC, `import_image` & panel path guard, GPU mipmapped image paints, Insert/Inspector UI, schema v4 + `m1b-v3.kyan` | M1b path pipeline (masks for path shadows and backdrops); U1, U2, U5 answered | All §7 headless tests and four gates passed at `bc56356` (135 workspace tests + `client`, 35 Metal render tests, 3 native, `nsh check` clean, `nsh test` 21/21). Lockdiff in `7afe402` added only `zune-jpeg 0.5.17` + `zune-core 0.5.5` and stayed frozen thereafter. Live macOS GUI verification and `Save As` stem fix landed in `f73232d` (`docs/reviews/m1-live-verify-cd.md`). |
| **M1d** (complete at `b0f80a5`; live-verified through `789b345`) | §8: Auto Layout engine (pass 1), canvas flow reorder + insertion bar + drag-out, Inspector Auto Layout & Sizing UI, materialized Components & Instances (pass 4), overrides, reset, detach, U7 delete guard, 10k R12 perf probe, Components UI (Insert menu, Layers diamonds, Components sidebar, Inspector), schema v5 + `m1c-v4.kyan` | M1a normalize; M1b inline text (editing text in instances); M1c images (overridable fills); U7 answered | All §8 headless tests and four gates passed at `b0f80a5` (165 workspace tests + `client` + 2 release 10k probes, 36 Metal render tests, 3 native, `nsh check` clean, `nsh test` 25/25 TSX + 3 native). Both `Cargo.lock` files byte-identical to `7afe402` (zero new crates). R12 10k decision recorded. Live macOS GUI verification completed through `789b345` (`docs/reviews/m1-live-verify-cd.md`, `docs/reviews/m1-deferred-live-verify.md`). |

**Reasons for keeping the order.**
- Text editing in M1a: no. It depends on an IME spike, which would put this run at risk.
- Images in M1b: they are independent of effects, but blocked on U1 and U2. If the user answers early, images may
  move to M1b. This is optional.
- Auto layout earlier: it needs only normalize. It stays with components, whose main use case is auto-layout
  components.

## 10. M1a node plan (serial, workspace root)

Each node implements §4.8 gate tests, UI, MCP, undo, tests and `docs/agent-api.md` for what it adds. It leaves the
four gates green and commits.

| Node | Scope | Sections |
|---|---|---|
| A `m1a-foundation` | Copy the docs. Generate and test the M0 fixture **before any schema change**. N5, N6, N9 and the proptest coverage gap. | §4.6, §5.9 |
| B1 `m1a-rotation-core` | Own `Affine`; schema v2 (rotation) and the migration chain; `rotation` in create/update; world transforms in `Scene` (the §5.2 seam); local-space hit-test; `NodeInfo` fields; Inspector Rotation | §4.1, §4.6, §5.1, §5.2 |
| B1b `m1a-rotation-commands` | Normalize framework with pass 0; `rotate_nodes`; rotation-aware `move_nodes` and ancestry helpers; Arrange menu (Rotate 90° CW/CCW) | §4.1 (reparent), §4.2, §4.3 (framework), §5.3 |
| B2 `m1a-rotation-render` | `Instance.xform`; rotated shapes, shadows and glyphs; oriented hover and selection overlay; clip chain in core and shader; rounded clip; export; pixel tests | §4.4, §4.5, §5.2, §5.5 |
| C `m1a-rotation-interaction` | Rotate zones and `Handle::Rotate`; Rotate gesture with Shift snap; rotated resize; multi-node rotate and resize policy for plain nodes; `frame_at` on the oriented box; cursors | §5.4.1–5.4.4 |
| D1 `m1a-groups-arrange` | Containers API; Group kind; group fit pass 2 and empty-group deletion; `group_nodes`, `ungroup_nodes`, `align_nodes`, `distribute_nodes`; Arrange menu and Inspector row; Layers group rows | §4.3, §5.1, §5.3, §5.6 |
| D2 `m1a-marquee-selection` | Marquee "Select" gesture; Select All and Alt shortcuts; group hit promotion and `hit_test deep`; multi-node move, resize and rotate including groups | §5.4.5–5.4.8 |
| E `m1a-live-smoke` | `apple-ship dev` and cua-driver with real drags; fix defects found (each with a test); write `docs/reviews/m1a-smoke.md` (initially blocked by host display lock; executed post-M1d in `docs/reviews/m1-live-verify-ab.md` and `docs/reviews/m1-deferred-live-verify.md`) | §9 M1a acceptance |

The 120-minute budget per node is the reason for splitting rotation into four nodes (B1, B1b, B2, C) and selection
into two (D1, D2).

## 11. Risks

| # | Risk | Mitigation |
|---|---|---|
| R1 | Translation-only assumptions survive. Known sites: `ancestry`, `frame_at`, `create()` origin `tools.rs:542`, overlay handle clip, `Target.rect`, export crop. | Route all world math through `Affine`. Grep `.x +`, `rect.x` and `origin` in core. Proptest against the closed form. |
| R2 | B1 → B2 seam: rotated nodes draw unrotated for two nodes (B1, B1b). | Explicit in §5.2. B2 follows. |
| R3 | Rounded frames now clip their children's corners (a visible change for M0 documents). | Changelog entry in `docs/architecture.md`. U6 lets the user veto. |
| R4 | Marquee on an unselected root frame body changes M0's drag-to-move for that case. | Selected frames still move. Clicking selects. U6. |
| R5 | `acquire` is busy during a marquee, like Pan. | Documented. A marquee lasts seconds. |
| R6 | Clip chain cost in deep trees. | Depth cap 8 with the scissor as fallback. |
| R7 | Rotated glyphs are soft (bilinear). | Accepted for M1. Transform-aware raster is a later option. |
| R8 | Pass 0 changes stored text sizes on open. | Not marked dirty. Documented for agents (a stored width can differ from the width that was sent). |
| R9 | The nsh host graph has never been probed with new crates (M1b+). | §4.11 procedure. Stop and report on conflict. |
| R10 | IME through a hidden sink: candidate window placement and blur behaviour [U]. | M1b starts with a spike. Visible-field fallback. |
| R11 | linesweeper is pre-1.0. | Errors map to `Validation`. i_overlay fallback behind the same function. |
| R12 | Materialised component sync cost. | M1d measures it. Virtual expansion is the evidence-gated fallback. |
| R13 | GPU memory from effect layers. | Pool, cap the side at 2048 with downsampling, log and skip on exhaustion. |
| R14 | cua-driver permissions are unavailable for the live smoke. | Record "blocked" with the reason. Never record a simulated pass. |

## 12. USER DECISIONS NEEDED

Each item gives a recommended default. A blocking item must be answered before the named phase starts.

**Answered by the user on 2026-12-20, at the M1a plan gate: every item takes its recommended default.**
- U1: (a) embedded, deduplicated base64 table in the single `.kyan` JSON, capped at 32 MiB per image.
- U2: PNG + JPEG only.
- U3: accept. New dependency lines inside existing lock entries (`serde` on `arrayvec 0.7.9` and `smallvec 1.16.6`) are allowed. Version changes and removals are still forbidden.
- U4: destructive booleans in M1.
- U5: isolate group and frame opacity.
- U6: accept all three M1a visible defaults.
- U7: reject deleting a main component that has live instances.

Later runs treat these as binding and do not ask again. The table below keeps the original options for reference.

| # | Question | Options | Recommended default | Blocks |
|---|---|---|---|---|
| U1 | How should images be stored on disk? | (a) embedded, deduplicated base64 table in the single `.kyan` JSON; (b) a `.kyan/` macOS document package (`document.json` + `images/<sha256>`); (c) a zip container; (d) a sidecar folder (not recommended) | **(a) embedded**, capped at 32 MiB per image. It keeps the atomic single-file save, needs no Info.plist/UTI package work (unverified with apple-ship/nsh), and the in-memory content-addressed store makes a later move to (b) a `file.rs`-only change plus a migration step. Opus and astra preferred (b) for photo-heavy work: incremental saves and clean git diffs. Choose (b) if multi-MB photos are a core workflow. | M1c |
| U2 | Which image formats in M1? | PNG + JPEG (`png` already locked, `zune-jpeg =0.5.17`), or also WebP and GIF (`image =0.25.10` with more crates) | **PNG + JPEG** | M1c |
| U3 | Does "Cargo.lock additions only" allow new dependency *lines* inside existing entries? linesweeper turns on `serde` for the already-locked `arrayvec 0.7.9` and `smallvec 1.16.6`. No version changes, 0 removed lines. | accept, or strict (use `i_overlay =9.3.0`, curves flattened) | **Accept** (the diff is pure additions) | M1b |
| U4 | Should boolean ops be live (editable operands) or destructive (result is a path; undo restores)? | live or destructive | **Destructive in M1**; live later | M1b |
| U5 | Should group and frame opacity < 1 composite as one layer (correct) when that changes how some M0 documents with translucent frames and overlapping children look? | isolate, or keep per-item multiply | **Isolate** | M1c |
| U6 | M1a visible defaults (not blocking; applied unless vetoed): rounded frames clip children at the corners; marquee starts on an unselected root frame's body; shadow offset rotates with the node | accept or veto each | **Accept all three** | (none; M1a applies them) |
| U7 | Delete a main component that has live instances? | reject, or detach the instances | **Reject** with a clear error | M1d |

## 13. Unverified items carried forward

1. `fwidth` AA under rotation and the softness of rotated glyphs (verified in offscreen Metal pixel tests in M1a and visually confirmed on the live Metal window in `docs/reviews/m1-live-verify-ab.md`).
2. nsh `Keystroke` parsing and AppKit `Option` delivery for canvas `capture_keys` (verified live in `3af2cce`: AppKit delivers composed characters like `å` on `Option+A`, so `ext/kyanbasu-native/src/canvas.rs` recovers `Key{A,H,D,W,V,S}` strictly on `<Canvas>` while Inspector fields keep `Option` character entry).
3. The hidden IME sink: z-order, focus, candidate-window tracking under 30° rotation and 200% zoom, index-0 preedit, blur raw-preedit cancellation, and same-frame selection/caret ordering are verified live with macOS Simplified Chinese Pinyin (`com.apple.inputmethod.SCIM.ITABC`) in `3af2cce` and `789b345`; live Japanese IME composition remains unverified on this host because no Japanese input source is installed.
4. Figma conventions cited as precedent: pivot, shadow rotation, group opacity on ungroup, empty-group deletion,
   marquee on frames, Alt shortcuts, image-as-paint.
5. Finder drop and image paste in nsh 0.10.
6. The nsh host graph with new crates (§4.11; verified under `nsh 0.10.1` for M1b's 7 path crates in `6c5f184` and M1c's `zune-jpeg 0.5.17` + `zune-core 0.5.5` in `7afe402`; M1d and post-M1 live fixes added no crates).
7. Every performance budget except the council scratch probes and the M1d 10k release probes (`snapshot::rebuild_10k` and `snapshot::components_10k` measured on Apple M4 Max; 10k hit-test, 10k marquee, and incremental dirty-source fan-out remain unmeasured).
8. `Opt+Cmd+K` (`alt+cmd+k`) menu accelerator delivery in a live macOS AppKit window (verified live in `docs/reviews/m1-live-verify-cd.md` and `verify-live-final.md`).
