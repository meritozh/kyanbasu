# Kyanbasu M1 architecture proposal — explore-astra

Status: **proposal, all M1 design claims unverified until implemented**. This is a read-only inspection of the current checkout plus a durable nsh 0.10 scratch probe. The repository was not edited. Existing architecture facts are cited to current files. The scratch app and screenshots are evidence from this run.

## 1. Current system map and hard boundaries

The document is version 1, a flat `HashMap<NodeId, Arc<Node>>` with ordered roots and frame child IDs. Nodes are parent-relative and currently support Frame, Rectangle, Ellipse and Text. Common geometry is x/y/width/height, paint, stroke, shadow, visibility and lock (`crates/kyanbasu-core/src/model.rs:9-20,117-148,176-212`). File persistence is a nested `kyanbasu` JSON tree, currently rejecting versions other than 1 (`crates/kyanbasu-core/src/file.rs:11-31,55-104`).

`Session` owns the mutable editor under a `parking_lot::Mutex`, publishes an `ArcSwap<RenderSnapshot>`, keeps undo/redo and the change ring, and owns text/font state (`crates/kyanbasu-core/src/session.rs:52-78`). The command enum already includes creation, update, movement, duplication, selection, camera, gesture, input, undo/redo and file lifecycle commands (`crates/kyanbasu-core/src/command.rs:103-207`). The only allowed mutation extension is more `Command` variants reduced by `Session::dispatch`.

The native Canvas is a Rust `#[component]`. It creates `gpu_view().renderer(...)`, makes the view focusable, captures keys, converts touch, press, pointer, wheel, pinch and key callbacks into `InputEvent`, then calls `session().dispatch` (`ext/kyanbasu-native/src/canvas.rs:35-48,94-203`). TSX panels are projections and dispatch commands. `canEdit()` is the TSX guard (`src/store/editor.ts:33-57`), while the core gate reports `not_in_control`, `agent_working` and `stopped_by_user` (`crates/kyanbasu-core/src/session.rs:80-119`).

Snapshots flatten the scene into painter-ordered `DisplayItem`s, carry immutable document/state/history/overlay, and include CPU geometry used by hit testing (`crates/kyanbasu-core/src/snapshot.rs:10-19,32-47,128-140`). The renderer consumes a snapshot, writes camera uniforms in pixel space using point camera plus frame scale, caches display-list revisions, and renders the scene and overlay with one instance stream (`crates/kyanbasu-render/src/lib.rs:168-217`). Existing text layout is parley 0.14 and the renderer-side glyph atlas is swash/etagere (`crates/kyanbasu-core/src/text.rs:1-18,87-130`, `docs/architecture.md:2.2`).

The agent API currently wraps document/query/editor/change/hit/input/export and lifecycle functions around the same `Session`; agent batches are run through `dispatch_labeled` (`crates/kyanbasu-agent/src/tools.rs:50-105,153-191`). Every M1 feature below adds a paired UI action and a typed MCP/CLI command, all reducing through `Session::dispatch`, with one atomic undo entry per batch or gesture.

## 2. First-principles architecture

The irreducible boundary is one serial reducer over immutable document versions. A renderer cannot mutate. A panel cannot own a second document. An agent cannot bypass the control gate. Therefore M1 should extend the current model with:

* `Document.version = 2` and a migration function `v1 -> v2`, with v1 reads always accepted and v2 writes saved. Migration adds defaults only, never changes existing IDs or point geometry.
* A reusable affine `Transform { translation: Vec2, rotation: f64, scale: Vec2 }` on every node. Keep x/y/width/height as the stable size/position representation for compatibility, and add `rotation` in radians around the node's normalized center. For future paths, add a local path transform only when required. Local-to-world is parent world matrix multiplied by node local matrix. Inverse matrices are used for hit testing. Frames and groups are nodes with children and the same transform.
* `Geometry` stores local shape and world quadrilateral/AABB. Selection bounds are the union of transformed corners, while rotate handles are in screen space. Axis-aligned export bounds use transformed visible descendants plus effects padding. A rotated frame clip uses a stencil/offscreen mask, not a scissor rectangle.
* `EditorState` gains `marquee`, `inline_edit`, `control_epoch`, and a transient preedit projection. Inline edit is editor state, not document state, until commit. A document text commit is one `UpdateNode`/`EditText` command.
* Renderer passes are explicit. Scene pass renders transformed nodes into an intermediate texture when effects or rotated clipping are present. Effect graph runs mask, blur and compositing passes. Final scene is composited to the frame target. Overlay pass draws selection, marquee, guides, caret, IME preedit and handles. At idle no animation frame is requested.
* Keep the current immutable `Arc<RenderSnapshot>` and `GpuWaker` publication mechanism. New caches must key by document revision plus transform/effect parameters and must be discarded on a new snapshot.

### Three architectural options considered

**A. Extend the current flat Arc-node reducer (recommended).** Add transform/effect/path payloads to `Node`, typed commands to the existing `Session`, and a display-list compiler. It preserves M0 migration, undo swaps and MCP semantics. Cost is a larger Node schema and O(N) snapshot compilation. It is right while the product is a single-user editor and the measured 10k-node budget is met.

**B. Scene graph of typed immutable components.** Store geometry, paint, text and effects in separate arenas referenced by nodes. This reduces per-node cloning and improves partial invalidation. It costs a migration of every current command, file format and agent schema. Choose only after profiling demonstrates Arc-node publication exceeds the budget.

**C. Retained render graph as source of truth.** Store render primitives and derive document nodes. It makes effects and boolean paths natural but makes undo, stable IDs and human/agent queries harder. Choose only if a future animation/compositor product outweighs the current document-centric API. It is rejected for M1.

## 3. Cross-cutting command, control and history contract

Add typed commands with explicit IDs and expected revision. Multi-object operations take an ordered `ids` list and normalize descendants to top-level targets. A command validates all targets, computes the new immutable versions, then publishes once. A failure rolls back the entire batch. A drag or marquee interaction starts a gesture, applies preview state, and commits one undo record on pointer-up. Cancel restores the gesture-start version. Agent `begin_work` is required before every edit/export-to-path. Viewer input may update hover, selection and camera only. User Stop cancels an agent gesture, returns control, clears held keys, and marks the stopped client until a later user-authorized `begin_work`. If control changes during inline edit, finish the preedit without committing, clear the overlay and caret, and return the document to its last committed text. Stop follows the same path.

The undo record remains node-version swaps and roots before/after. For transforms, alignment, grouping and text, store before/after `Arc<Node>` pairs. For path/boolean operations, store the resulting path blob and all changed node versions. Selection, camera, marquee and caret are never history.

## 4. Feature designs

### 4.1 Rotation (M1a)

**Model.** Add `rotation: f64` to common node data, default zero. Frames, groups and all shape/text/image/path nodes rotate around the local center. `Transform2D` is serialized only with finite values and normalized to `(-pi, pi]`.

**Commands and gate.** `SetRotation { ids, angle, relative }`, `RotateByGesture { ids, start, delta }`, plus `SetTransform` for agent exact transforms. All pass the same `Session::dispatch` gate and expected revision.

**Undo.** One batch or gesture, swapping node versions.

**Rendering.** Convert local matrices to world matrices while compiling `DisplayItem`. Use transformed quad vertices. Use stencil/offscreen clip for a rotated frame. Overlay handles are generated from the screen-space AABB and rotate handle offset in screen points.

**Interaction/hit testing.** Handles first. Rotate handle uses pointer angle around the selection center, with Shift snapping to 15 degrees and Alt rotating around the opposite corner. Shape hit tests inverse-transform the world point into local space. Selection bounds are transformed-corner AABB. Export computes transformed descendant bounds with effect padding.

**MCP/UI.** Toolbar rotate mode and inspector Rotation field. MCP `set_transform`, `rotate`, `get_node` returns rotation and world corners. CLI mirrors MCP.

**Tests.** Matrix inverse/compose, nested frame rotation, snapping, rotated clip, rotated hit test, export bounds and one-undo gesture.

**Risk.** Existing axis-aligned `Geometry.rect` and scissor assumptions are widespread. Mark all remaining axis-aligned helpers as migration shims and add rotated tests before enabling rotated frame clips.

### 4.2 Marquee, multi-selection, align/distribute/group (M1a)

**Model.** Keep selection IDs in `EditorState`. Add `Group` as a Frame-compatible node with `is_group: true` or reuse Frame with `group_kind` metadata. Group children keep their local transforms. Grouping computes a world selection bounds, creates a group at that bounds, then rewrites child parent and local transforms so world geometry is unchanged. Ungroup reverses this.

**Commands.** `BeginMarquee`, `UpdateMarquee`, `CommitMarquee`, `Align { axis, edge }`, `Distribute { axis, mode }`, `Group`, `Ungroup`, `SetSelection`. Align/distribute operate on top-level selected nodes in the same parent. Distribution is equal gaps between transformed AABBs and rejects fewer than three nodes. Group and ungroup are atomic.

**Undo.** Selection changes are excluded. Group/ungroup and alignment are one record.

**Rendering.** Overlay draws a dashed marquee rectangle and multi-object bounds. Scene remains painter ordered. Group opacity/clip follows frame semantics.

**Hit testing.** Pointer-down in empty select space starts marquee. Normalize screen rectangle into world AABB for candidate filtering, then test visible unlocked nodes. Shift toggles. Reverse paint order remains the click hit rule.

**MCP/UI.** Toolbar Select mode, marquee by drag, Align/Distribute menu, Group/Ungroup buttons and shortcuts. MCP tools `set_selection`, `align`, `distribute`, `group`, `ungroup`, `simulate_input`.

**Tests.** Empty/partial marquee, locked/hidden ancestors, nested selection normalization, align with rotation, exact equal gaps, world-preserving group/ungroup, one undo.

**Risk.** Alignment semantics with rotated nodes need a deliberate AABB rule. Recommendation is transformed world AABB for user predictability, documented in agent-api.

### 4.3 Pen, vector paths, dashed strokes and boolean ops (M1b)

**Model.** `NodeKind::Path { path: PathData, closed, fill_rule }`, where PathData is a compact command list of Move/Line/Quad/Cubic/Close with f32 coordinates. Stroke gains dash array, dash offset, cap, join and miter limit. Boolean results store a canonical flattened path with source IDs in metadata for provenance.

**Commands.** `CreatePath`, `EditPathPoints`, `SetStroke`, `Boolean { op: Union|Subtract|Intersect|Exclude, ids }`.

**Undo.** Node-version swaps and source deletion/restoration in one batch.

**Rendering.** Tessellate fills/strokes on CPU into immutable vertex/index buffers cached by path revision and transform scale. Dashed strokes are expanded in path space. Use lyon 1.x pinned exactly only if its resolved dependency set remains compatible. If a new crate cannot resolve under the existing toolchain, stop before changing locks.

**Hit testing.** Flatten or use analytic segment distance in local space. Fill rule is nonzero/even-odd. Pen pointer state is transient and commits on close/double-click.

**MCP/UI.** Pen toolbar and node-point overlay. MCP path creation/edit and boolean tools with explicit IDs. CLI same schemas.

**Tests.** Round-trip path serde, dash phase, open/closed hit tests, self-intersection, boolean degeneracies and deterministic export.

**Risk.** Boolean robustness and deterministic floating point. Pin lyon exact only after a compile probe. Everything in this subsection is unverified.

### 4.4 Inline on-canvas text and IME (M1b)

**Model.** Text node content stays a committed string. `InlineEditState { node_id, selection: parley::Selection, compose_range, preedit, origin, epoch }` is transient. On commit, dispatch `UpdateNode` with content. Use UTF-8 byte indices internally, convert native UTF-16 selections at the overlay boundary.

**Parley 0.14 API.** `parley::editing::PlainEditor<T>` owns a buffer, layout and `Selection`. `Selection::from_point`, `word_from_point`, `line_from_point`, `text_range`, `next_visual`, `previous_visual`, `extend_to_point` provide hit testing and selection geometry. `Selection::geometry` returns bounding boxes. `PlainEditorDriver` provides `insert_or_replace_selection`, `delete`, `backdelete`, movement, `select_all`, `set_compose`, `clear_compose`, `finish_compose` and `move_to_point` (`~/.cargo/registry/src/.../parley-0.14.0/src/editing/selection.rs:30-52,104-159,165-192,425-503`; `.../editing/editor.rs:87-170,235-350,385-430,486-548`). Preedit is represented by `set_compose(text, cursor)` and byte range helpers, then either `clear_compose` or `finish_compose`.

**nsh proof.** Installed IME sources include `com.apple.inputmethod.SCIM` ITABC (`defaults read com.apple.HIToolbox AppleSelectedInputSources`). The scratch project at `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/astra` uses exact nsh 0.10.0 and a real Rust `gpu_view` component plus an `nsh/base` Input overlay at left/top 96 points. `nsh check` passed and `nsh test` passed one test. Native `cua-driver` HID keys produced a marked composition visible in `ime-marked.png`: the field value remained empty, the status read `composition=marked:n ha`, and the underlined preedit was positioned in the overlay at the canvas point. Pressing Space ended composition and produced `ime-after-space.png` with `composition=committed:nha`. Real Backspace, Left and Cmd+A HID posts were delivered and confirmed by AX readback, although the current SCIM session did not produce a Chinese glyph during this run. Candidate-window geometry was not independently observable. Therefore the proven mechanism is marked/preedit and commit through an overlaid native Input. Chinese/Japanese candidate selection is **unverified**. No system input settings were changed.

**Decision.** Use a transparent/visually integrated native `Input` overlay above gpuView while editing. Position it from parley caret bounds transformed by camera. It is the best nsh 0.10 route shown by evidence. Do not attempt to make gpuView itself an IME client without a new, verified nsh API.

**Control.** A user or agent acquiring control while a user edit is open cancels preedit and restores the committed document. Stop does the same. Normal commit is one dispatch and one undo entry. Agent text commands never mutate transient preedit.

**Tests.** Native manual probe, headless Input composition API test, parley cursor/selection tests, CJK fallback render, IME cancel/commit on Stop and agent acquisition, UTF-16/UTF-8 mapping.

### 4.5 Effects, blur, background blur and text shadows (M1c)

**Model.** Add `Effect { kind, radius, opacity, blend }` and `background_blur` to nodes. Add text shadow list to Text style. Effects are serializable and versioned.

**Commands/UI/MCP.** `SetEffects` and `SetTextShadows`, with inspector controls, toolbar effect menu and MCP equivalents. Undo is one batch.

**Rendering.** Scene pass emits masks into an offscreen texture. Build a graph of mask, separable horizontal/vertical Gaussian blur, background sample and composite passes. Cache intermediate textures by viewport size and effect graph key. Text shadows reuse glyph atlas masks and blur pass. Clip/effects expand export bounds by blur radius.

**Tests/risk.** Golden PNG at multiple scales, clipping, transparent background and nested effects. Main risk is Metal texture format and memory. Keep one wgpu 30.x and use the existing `nsh_gpu::wgpu`; no new wgpu crate.

### 4.6 Images (M1c)

**Model/options.** (1) Embedded bytes in document are portable but inflate JSON and duplicate bytes. (2) Package bundle with content-addressed files is efficient and portable as a unit but needs package lifecycle. (3) Sidecar path is small but fragile and breaks sharing. Recommend package-bundle content-addressed assets with an optional embedded thumbnail and a missing-asset placeholder. User decision is still required.

**Commands/UI/MCP.** `CreateImage { asset_id, ... }`, `RelinkImage`, `EmbedImage`, `RemoveAsset`; image picker/drop target and inspector; agent tools accept bytes or a package-relative path. Undo includes asset reference changes, not external file deletion.

**Rendering/hit tests.** Decode off the render thread into immutable RGBA/texture resources, atlas small images, preserve aspect fit/fill, use transformed quad hit tests. Cache by asset hash and scale bucket.

**Tests/risk.** Package reopen, missing asset, EXIF orientation, large image budget and export. Exact image decoder crate/version is unverified and must be pinned after a resolver probe.

### 4.7 Auto layout (M1d)

**Model.** Frame gets `LayoutStyle { mode, direction, gap, padding, align, justify, wrap, sizing }`; child gets grow/shrink/basis and absolute positioning flag. Keep authored x/y as fallback when mode is None. Layout output is derived, not serialized as authored geometry.

**Commands/UI/MCP.** `SetLayout`, `SetLayoutChild`, `ApplyLayout`; frame inspector controls and toolbar layout panel; MCP tool names mirror them. `ApplyLayout` is an explicit document edit and one undo entry.

**Rendering/hit tests.** Compute layout in snapshot compilation with a pinned exact layout crate only after compatibility check. Hit tests use derived geometry while commands preserve local authored values. Avoid layout in renderer.

**Tests/risk.** Deterministic wrapping, nested rotation, min/max, cycles and migration. Layout/transform feedback loops are the main risk. Unverified until a crate probe passes.

### 4.8 Components (M1d)

**Model.** Add `ComponentDefinition { id, root, name, version }`, `Instance { definition_id, overrides }`. Keep definitions in Document, instances as nodes with override maps. Stable IDs never alias retired IDs.

**Commands/UI/MCP.** `CreateComponent`, `DetachInstance`, `SetOverride`, `UpdateComponent`; toolbar/component panel and context menu; MCP tools for definition/instance operations. Each is dispatch-gated and undoable.

**Rendering/hit tests.** Expand instances into immutable display items with an instance-to-definition transform and override resolution. Hit results return instance ID and definition path. Never mutate definition during instance paint.

**Tests/risk.** Override inheritance, nested components, detach, IDs, save/reopen and agent query. Recursion/cycles need validation. All unverified.

## 5. Render pass structure and budgets

At 10k nodes target release budgets are 2 ms for scene compilation, 4 ms for a simple GPU frame, and 16 ms end-to-end at 60 Hz. A 4096-pixel side cap remains. Use point camera units and `pixel = point * frame.scale()`. Reuse glyph/path/textures during pinch, then sharpen after gesture end. Bound caches by bytes and evict LRU. Instrument snapshot compile, hit test, tessellation, texture allocation and export separately. These are proposed budgets, not measured facts.

Pass order is background clear, scene/effect graph, final composite, overlay. A scene with only axis-aligned M0 primitives can keep the current direct target path. Rotated clips or effects select an offscreen target. The renderer loads one immutable snapshot per frame and never holds the editor lock.

## 6. Versioning and M0 migration

Implement `Document::migrate(value)` before deserialization. Accept format `kyanbasu`, versions 1 and 2. For v1, add rotation 0, empty effects/assets/components/layout, and convert old text fields unchanged. Reject unknown future versions with a structured error. Save always emits the current version. Add fixtures from every M0 document shape and assert open-save-open retains IDs, points, paints, text and ordering. Migration is required before any M1 schema write.

## 7. Phase order

The requested order is sound and should be retained.

* **M1a:** migration scaffolding, transform matrices/rotation, rotated clips/export bounds, marquee, multi-selection, align/distribute, group/ungroup, agent/UI commands and tests. It is the dependency for all later world-space interaction.
* **M1b:** path schema/tessellation, pen, dash/boolean, inline text overlay, parley editing state and IME. It depends on transform/hit testing and migration.
* **M1c:** image package decision and asset store, effect graph, layer/background blur, text shadows. It depends on transformed bounds, render targets and export.
* **M1d:** auto layout then components. Components depend on stable transforms and layout-derived child geometry. If the council wants an order change, the only defensible alternative is moving image assets before M1b so path/text can reuse a package resource service. I recommend retaining the user order to limit cross-phase risk.

## 8. Exact dependency policy

No existing dependency may move. Use `nsh-core = "=0.10.0"`, `nsh-gpu = "=0.10.0"`, and keep `nsh-dev = "=0.10.0"` under `cfg(any())`. New crates must use exact versions. The proposed pins are `lyon_tessellation = "=1.0.23"` for deterministic path fill/stroke tessellation, `image = "=0.25.10"` with only required decoders for immutable RGBA asset loading, and `taffy = "=0.15.1"` for derived flex-like auto layout. The local registry metadata reports Rust 1.88 for image 0.25.10 and Rust 1.71 for taffy 0.15.1, both below the required 1.100.1, but full workspace resolution and feature compatibility remain **unverified**. Do not add another wgpu crate. Effects use existing `nsh_gpu::wgpu`.

## 9. Evidence and open findings

Verified this run

* Current source map and command/control/render boundaries cited above.
* Scratch app files under `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/astra/` compile and test with exact nsh 0.10.0.
* `cua-driver` real HID keys reached the overlay Input. Marked composition and commit screenshots are `ime-marked.png` and `ime-after-space.png`.
* Current system input sources include SCIM ITABC. No system setting was changed.

Unverified

* Native GPU IME without overlay, Chinese/Japanese candidate-window placement, and exact candidate selection in this host.
* Rotated clip performance, effect graph memory, boolean robustness, image decoder choice, layout/component schema, and all M1 commands/tests.
* The proposed 10k-node and frame-time budgets.

