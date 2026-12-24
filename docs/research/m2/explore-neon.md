# Kyanbasu M2 Architecture Proposal — Architect #1 (`neon`)

Date: 2026-12-24\
Baseline: `/Users/gaowanqiu/Develop/kyanbasu` `main` at `93e6c94` (`../acp-universe` at `06f8428`, M1a–M1d complete & live-verified, schema `CURRENT_VERSION = 5`, lockfiles frozen at `7afe402`: root `421` / native `396` packages, single `wgpu 30.0.2`, `nsh 0.10.1`, `rustc 1.100.1`) `[V]`.\
Scratch probes: `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/neon/`.

**Labels:** `[V]` verified against cited file:line or real command/probe output in this session; `[U]` unverified design target, external convention, or runtime behavior to validate in implementation.

---

## 0. Executive Summary & Architectural Thesis

M1 proved that Kyanbasu's core architecture — flat `HashMap<NodeId, Arc<Node>>` with `Arc<Node>` swap undo, single `Session::dispatch` gate, immutable `Arc<RenderSnapshot>` published via `ArcSwap`, and deterministic `Document::normalize` passes — scales cleanly to 10,000 nodes (`Scene::build` `1.44–1.62 ms` median `[V architecture.md:711-712]`) and supports rotation, paths/booleans, inline IME text, blur/backdrop/image effects, auto layout, and materialized components.

M2 adds 8 user-approved pillars plus M1 tech debt. Applying **first principles**, three structural insights govern the entire M2 design:

1. **One document graph, multiple root lists (`pages: Vec<Page>`):** Keep the single flat `Document.nodes: HashMap<NodeId, Arc<Node>>` and replace `roots: Vec<NodeId>` with `pages: Vec<Page { id, name, roots, background?, mode_overrides }>`. Cross-page component references, `NodeId` uniqueness, `Entry` pointer-swap undo, `ImageStore` GC, and `guard_delete` all work with zero ID-remapping or cross-store indirection, while `Scene::build` only traverses the active page (making multi-page files *faster* per frame).
2. **One unified, indexed `Document::normalize` pipeline:** M1d's `2.61–2.70 ms` 10k fan-out normalize bottleneck (`[V architecture.md:713]`) is caused by 9 redundant full-document scans — including an unconditional `500 µs` capture of 9,900 `originals` (`[V r12_probe]`). Adding a derived, non-serialized `DocIndex` (`source -> copies`, `component -> instances`, layout/group counters) brings 99-copy leaf propagation to **`3.54 µs` median (`11.17 µs` p95)** (`[V r12_probe]`) — a **> 700×** speedup — creating generous headroom for M2's Variables/Modes and Component Sets/Variants inside `normalize`.
3. **Near-zero dependency footprint (1 added crate across all of M2):** Real offline lockfile probes across BOTH `Cargo.lock` and `ext/kyanbasu-native/Cargo.lock` prove `roxmltree 0.21.3` is **already locked** via `fontique 0.14.0` (`[V]`). Adding only `svgtypes = "=0.16.2"` (`added=1, removed=0`, zero third-party `DEPS-CHANGED`, single `wgpu 30.0.2`) covers SVG import cleanly while preserving editable shapes and `<text>`, whereas `usvg` either silently drops `<text>` (`default-features = false`, `[V]`) or duplicates `harfrust 0.12.0` (`DEPS-CHANGED parley_engine 0.14.0`, `[V]`). Every other M2 pillar requires **zero** new crates (`nsh-core 0.10.1` already ships clipboard & `onFileDrop` `[V]`; `parley 0.14.0` + `swash 0.2.11` already support rich spans & color emoji).

---

## 1. Binding Invariants Carried Into M2

Every M2 phase preserves M0/M1 invariants (`[V docs/m1-architecture.md:58-77]`):
- **Single mutation choke point:** Every document and editor edit enters through `Session::dispatch` (`Origin::Ui | Input | Agent { client }`). Undo remains `Arc<Node>` pointer swaps (`history.rs:10-24 [V]`).
- **Exclusive human/agent control:** Default-deny gate (`session.rs:692-709 [V]`, `command.rs:289-305 [V]`) and TSX `!canEdit()` (`src/store/editor.ts:88 [V]`). Every new view-only command must be explicitly justified and tested.
- **Lock-free rendering:** Renderer consumes immutable `Arc<RenderSnapshot>` only, never holding `Session.editor` across `render()`.
- **Schema migration continuity:** All existing committed fixtures (`m0-v1.kyan`..`m1c-v4.kyan`) plus a new `m1d-v5.kyan` captured *before* v6 must open identically via pure `serde_json::Value` migrations (`file.rs:62-75 [V]`). Unknown future versions fail with `Validation { path: "version" }`.
- **Toolchain & lockfile discipline:** Never bump/downgrade `nsh` (`0.10.1`), `wgpu` (`30.0.2`), `rustc` (`1.100.1`), `apple-ship`, or any locked crate. Any new crate is pinned `=x.y.z` and verified with `lockdiff.py` (`removed=0`, zero version moves, single `wgpu 30.0.2`).
- **Four-way parity:** Every feature ships with UI entry point, MCP/CLI entry point, undo/redo, `docs/agent-api.md` coverage, and automated tests across all 4 gates (`cargo test --workspace`, native `cargo test`, `nsh check`, `nsh test`).

---

## 2. Pillar 1 — M1 Tech Debt & Polish (M2a)

### 2.1 R12: Incremental Dirty-Source `Document::normalize` (Target: `<= 0.5 ms` at 10k fan-out)

**Verified root cause (`[V]`):** Reading `document.rs:177-244`, `layout.rs:103-121, 308-335`, and `components.rs:456-624` reveals that editing one child (`box0`) in `components_10k` (`snapshot.rs:1015-1085`, 1 main + 99 rect children + 99 instances = 10,000 nodes) triggers **9 full-document scans (~90,000 node visits)** per `normalize_checked`:
1. `path::refit` scans all 10,000 nodes (`document.rs:184`).
2. `layout::measure_leaves` scans all 10,000 nodes (`layout.rs:104`).
3. `layout::run` scans all 10,000 nodes (`layout.rs:309`).
4. `fit_groups` scans all 10,000 nodes (`document.rs:207`).
5. `instance_order` scans all 10,000 nodes (`components.rs:402`) and re-walks `main`'s 100 nodes 99 times.
6. `matching_tree` compares all 9,801 leaf `NodeInit` structs (`components.rs:417-454`) even though only `box0` changed.
7. Unconditional `originals` capture clones `String` + `Arc<Node>` for all **9,900 instance nodes** (`components.rs:601-605`).
8. Post-sync `self.settle(measure)` repeats scans 1–4 across all 10,000 nodes (`components.rs:609`).
9. Final `Arc::ptr_eq` restoration compares all 9,900 `originals` (`components.rs:612-622`).

**Real M4 Max probe (`[V scratch/neon/r12_probe/bench.rs]`, `rustc -O`, 51 samples, 10,000 nodes):**
| Operation | Median | p95 | Significance |
|---|---:|---:|---|
| Incremental dirty-source 99-copy sync | **3.54 µs** | **11.17 µs** | **> 700× faster** than `b0f80a5` normalize (`2.61–2.70 ms`) |
| Full 99-instance `originals` capture alone | **499.92 µs** | **509.83 µs** | Consumed the entire `500 µs` budget by itself |
| `HashMap<NodeId, Arc<Node>>` 10k clone | **106.63 µs** | **149.33 µs** | Confirms `HashMap` stays; `imbl` not needed yet |

**Options for R12:**
- **Option A — Derived `DocIndex` cached on `Document` (behind `#[serde(skip)] OnceLock<Arc<DocIndex>>` or incrementally maintained) + dirty-set `normalize(dirty)`:**
  - `DocIndex` stores: `source_to_copies: HashMap<NodeId, Vec<NodeId>>`, `component_to_instances: HashMap<NodeId, Vec<NodeId>>`, `has_paths: bool`, `has_text_or_bounds: bool`, `layout_frames: BTreeSet<NodeId>`, `groups: BTreeSet<NodeId>`.
  - `Session::dispatch` already computes changed IDs between `base` and `draft` (or tracks mutated IDs during `apply()`). Pass `dirty: &BTreeSet<NodeId>` into `normalize_checked(dirty, measure)` (the signature in `document.rs:174` already has `_dirty: &BTreeSet<NodeId>` `[V]`!).
  - **Fast path (property-only dirty leaves):** When no structural edit occurred (`children`, `kind.tag()`, `overrides`, `component` unchanged) and every dirty node is a non-container source leaf, look up `source_to_copies[id]` directly, update only those `k` copies (skipping overridden fields), and run `settle` *only* if `layout_frames` or `groups` intersect the touched trees (or if a touched node is a `Path` or `Text`/bounded leaf).
  - **Guarded `originals` capture:** Only capture pre-settle `originals` for a touched root tree if that tree contains at least one layout frame or group (`components.rs:601`).
  - **Structural fallback:** Any structural edit, new/detached instance, reset overrides, or open/undo runs the existing topological `instance_order` scoped to affected mains and rebuilds/updates `DocIndex`.
  - *Strength:* Zero serialization change, keeps D17 materialized instances, achieves `< 0.1 ms` normalize on 10k fan-out `[V probe]`.
  - *Risk:* Index staleness if any mutation path bypasses invalidation. Mitigated by storing `DocIndex` inside `Document` (cleared on `Arc::make_mut` structural ops or validated in `debug_assert!` against full scan in tests).
- **Option B — Switch to virtual component expansion in `Scene::build`:**
  - *Cost:* Breaks real node IDs for inline text editing, overrides, hit-test, PNG export, and undo; unnecessary since `Scene::build` already passes at `1.44–1.62 ms` (`<= 2.0 ms`).
- **Recommendation:** **Option A.** Also add an optional `validate_incremental(dirty)` fast-check or keep full `Document::validate()` only on structural/open/test builds (or optimize `validate()` to skip re-validating `Arc::ptr_eq` unchanged nodes against the previous validated `Arc<Document>`, cutting full `Session::dispatch` from `6.1 ms` to `< 2.0 ms` `[U]`).

### 2.2 Async `import_image` / `load_image` Decode on Desktop UI

**Verified state (`[V]`):** `kyanbasu-agent/src/tools.rs:190` already runs `import_image` inside `tokio::task::spawn_blocking`, and `ImageStore::insert` (`image.rs:93-113`) already decodes outside both `Session.editor` and `ImageStore` locks. However, `ext/kyanbasu-native/src/bridge.rs:469-485` exposes `Kyanbasu::import_image` and `Kyanbasu::load_image` as **synchronous `pub fn`**, blocking the nsh engine/UI thread while decoding up to 32 MiB / 8192² PNG/JPEG images.

**Design:**
- Convert `Kyanbasu::import_image` and `Kyanbasu::load_image` in `bridge.rs` to `pub async fn` (matching existing `pub async fn pick_open_path` / `pick_image_path` at `bridge.rs:452-466 [V]`).
- Offload the blocking file read + `Session::load_image` decode to a dedicated blocking thread (`tokio::task::spawn_blocking` on a shared runtime or `std::thread::spawn` + `oneshot` channel so it works identically in both the nsh runtime and headless `nsh test` host).
- Return `Result<String, String>` to TSX; `chooseImage()` in `src/store/editor.ts:123-139` (`[V]`) already awaits `pickImagePath()` and checks `generation === docMeta().generation && canEdit()` — recheck both after `await Kyanbasu.importImage(path)` / `loadImage(path)` (and `Session::dispatch` itself rechecks exclusive control under the mutex).
- Reuse this exact async pipeline for M2 Pillar 3 image paste and Finder drag-drop!

### 2.3 M1c/M1d Non-Blocking Review Edge Fixes (all 4 from `docs/m1-architecture.md:883 [V]`)

1. **`boolean_nodes` on `Hug` layout `Frame` (`document.rs:461-467 [V]`):** Reset `node.layout_sizing` `Hug` axes to `SizingMode::Fixed` when building the resulting `NodeKind::Path`, so `validate()` succeeds cleanly.
2. **Detaching an inner instance inside an outer main (`components.rs:326-348 [V]`):** When detaching a nested instance that sits inside an outer main, preserve `OverrideField::Layout` and `OverrideField::ClipContent` compatibility when outer instances sync against the newly converted `Frame`.
3. **Inspector `Radius` / `Auto Layout` & `eligibleComponent()` (`src/panels/Inspector.tsx`, `src/store/editor.ts:246-250 [V]`):** Allow `Radius` and `Auto Layout` controls when `kind === "frame" || kind === "instance"`, and allow `eligibleComponent()` to wrap a standalone top-level instance root (`kind === "instance" && !n.source`) into a new main component (matching core `CreateComponent`, which only rejects `source.is_some()` descendants `[V components.rs:128-132]`).
4. **No-op `X`/`Y` override suppression & `Fill` group resize (`components.rs:159-165`, `tools.rs`):** Skip recording `OverrideField::X`/`Y` in `track_fields` for `LayoutPositioning::Auto` children inside a layout container; when handle-resizing a `Group` with `SizingMode::Fill` on an axis, switch that axis to `SizingMode::Fixed` just like `Frame`/leaf nodes (`model.rs:588-599 [V]`).

---

## 3. Pillar 2 — Multi-Page & Cross-Page Components (Deep Design #1)

### 3.1 Structural Options Analysis

| Aspect | Option A: `pages: Vec<Page>` + shared `Document.nodes` (Recommended) | Option B: `NodeKind::Page { children }` inside `Document.nodes` | Option C: Per-page isolated `NodeStore`s (`Page { nodes, roots }`) |
|---|---|---|---|
| **Mechanism** | `Document` replaces `roots: Vec<NodeId>` with `pages: Vec<Page { id, name, roots, background, mode_overrides }>`. All nodes across all pages live in one `Document.nodes: HashMap<NodeId, Arc<Node>>`. Each root node's `parent` remains `None` (or we track `page_of` via `DocIndex`). | Add `NodeKind::Page { children, background }` as top-level nodes in `Document.roots`; every canvas root has `parent: Some(page_id)`. | Each `Page` owns its own `HashMap<NodeId, Arc<Node>>`. Cross-page components require `(PageId, NodeId)` tuple refs. |
| **Cross-page components** | **Trivial:** `Instance.component: NodeId` and `node.source: Option<NodeId>` work unchanged across pages! `guard_delete` and `sync_instances` see all pages in one map. | Works in one map, **but** leaks `Page` into every `NodeKind` match (`accepts_child`, `parent`, `depth`, `world_transform`, `move_nodes`, `top_level`, `NodePatch`, `OverrideField`, `MAX_DEPTH`). | **High friction:** Every lookup (`doc.get(id)`, `owner`, `subtree`, `ImageStore::validate`, `Entry::Swap`) must become page-qualified; moving a node across pages rewrites maps. |
| **Undo (`history.rs`)** | `Entry` adds `pages: Option<[Vec<Page>; 2]>` (just like `roots: Option<[Vec<NodeId>; 2]>` at `history.rs:21 [V]`) plus `page_id` hint for UX. `Swap` stays unchanged `Arc<Node>` swaps. | Pages live in `swaps`, so `DeleteNodes` could accidentally delete a page unless guarded everywhere. | `Entry` must carry per-page swap tables and cross-page move transactions. |
| **Scene performance** | `Scene::build(doc, active_page, ...)` walks **only `page.roots`**, so inactive pages cost **0 ms** to render and hit-test! | Same, by starting traversal at `active_page.children`. | Same. |
| **Hidden cost / risk** | Commands accepting `parent: None` must know *which* page (`page_id?: PageId`, defaulting to `EditorState.active_page`), and `move_nodes` across pages must specify target `page_id` or parent on another page. | `Node.parent == Some(page_id)` breaks every `parent == None` root check in `document.rs`, `tools.rs`, `snapshot.rs`, `App.test.tsx`, and MCP `get_node` callers expecting root nodes to have `parent: null`! | Breaks flat `NodeId` contract across MCP (`get_node{id}` would need `page_id` or O(pages) scan). |
| **When it wins** | Always, for Kyanbasu's flat-ID + cross-page component architecture. | Only if pages themselves could be nested or styled like nodes (they cannot). | Only for multi-GB lazy-loaded page files (out of scope for single-file `.kyan`). |

**Recommendation: Option A (`pages: Vec<Page>` with shared `Document.nodes`).**
From first principles, a Page is a **canvas partition** (not a visual node with `x, y, width, height, rotation, fills, stroke, opacity`). Keeping `Page` as a first-class struct alongside `Document.nodes` keeps `Node.parent == None` invariant for every page-root node, avoids polluting `NodeKind` / `NodeInit` / `NodePatch` / `MAX_DEPTH`, preserves globally unique `NodeId`s for cross-page components and MCP `get_node { id }`, and keeps `history::Entry` identical in structure (`roots` becomes `pages`).

### 3.2 Concrete Model & Schema v6

```rust
pub type PageId = String; // same valid_id regex ^[A-Za-z0-9_-]{1,64}$, allocated from next_id as "p<N>" or client-supplied

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub id: PageId,
    pub name: String,
    pub roots: Vec<NodeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>, // "#rrggbbaa", None => workspace default #f5f5f5ff
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mode_overrides: BTreeMap<CollectionId, ModeId>, // M2d Variables (omitted when empty)
}

pub struct Document {
    pub version: u32,           // 6 in M2a
    pub id: String,
    pub name: String,
    pub next_id: u64,
    pub pages: Vec<Page>,       // invariant: !pages.is_empty(), unique PageId, disjoint root subtrees covering 100% of nodes
    pub nodes: NodeStore,
    pub(crate) retired: BTreeSet<NodeId>, // shared across NodeIds & PageIds so IDs never collide/alias
    // ... M2d: variables: VariableStore
}
```

**On-disk `.kyan` v6 (`file.rs`):**
```json
{
  "format": "kyanbasu",
  "version": 6,
  "images": { ... },
  "document": {
    "id": "...",
    "name": "...",
    "next_id": 12,
    "retired": [],
    "pages": [
      { "id": "p1", "name": "Page 1", "children": [ /* nested nodes */ ] }
    ]
  }
}
```
- **Migration `v5_to_v6` (`file.rs`):** Moves `document.children` into `document.pages = [{ "id": "p1", "name": "Page 1", "children": old_children }]` (picking a fresh `p<N>` ID if `"p1"` already exists in `nodes` or `retired`, advancing `next_id` as needed) and sets `version = 6`.
- **Fixtures:** Capture `crates/kyanbasu-core/tests/fixtures/m1d-v5.kyan` on v5 *before* bumping to v6 (containing auto-layout frames, materialized components + overrides, embedded images, blurs, paths, groups, retired IDs). All five fixtures (`m0-v1`..`m1d-v5`) must migrate to v6 cleanly and round-trip idempotently.

### 3.3 Per-Page Editor State, Active Page & Exclusive Control

**`EditorState` extensions (`snapshot.rs:87 [V]`):**
- `pub active_page: PageId` (always valid: points to an existing page in `doc.pages`; defaults to `doc.pages[0].id` on `NewDocument` / `Open` or if active page is deleted).
- `pub page_views: BTreeMap<PageId, PageView>` where `PageView { camera: Camera, selection: Vec<NodeId>, expanded: BTreeSet<NodeId> }` (in memory only, NOT persisted in `.kyan` unless user wants camera persistence — see §12 U-M2-1).
- On `SetActivePage { page_id }`:
  1. Save current `(camera, selection, expanded)` into `page_views[old_active_page]`.
  2. Switch `active_page = page_id`, clear transient `hover`, `input` (pen/point-edit), and finish/reject active gesture/text-edit (if controller has an active gesture or IME composition, return `Busy`; if idle `text_edit`, auto-commit first!).
  3. Restore `(camera, selection, expanded)` from `page_views[page_id]` (pruning deleted IDs) or initialize default `Camera::default()` + empty selection.
- **Exclusive Control Gate for `SetActivePage` (CRITICAL DECISION — §12 U-M2-1):**
  - *Option 1 (Recommended):* `SetActivePage` is in **`changes_view()`** (`view_only()` = true), matching `SetCamera`, `SetSelection`, `ZoomToFit`, `SetLayerExpanded` (`command.rs:295-305 [V]`).
    - **Wait — subtle interaction!** What if an agent is editing Page 1 while the user switches to view Page 2?
    - If `EditorState.active_page` is shared between user and agent, a viewer switching pages mid-agent-turn would change what an agent's `create_node { parent: null }` (implicit active page) targets!
    - **First-principles fix:** Keep `SetActivePage` in `changes_view()` for UI browsing, **AND** make `CreateNode` / `CreateInstance` / `ImportImage` / `ImportSvg` accept an explicit optional `page: Option<PageId>`! When `Controller::Agent` is active and the viewer switches pages, record `viewer_page: Option<PageId>` (or require agent writes with `parent: None` to target `agent_page` captured at `acquire` / updated by agent's `SetActivePage`, while rendering the viewer's `active_page`!).
    - *Simpler alternative (Option 2):* Keep a single `active_page`; while `Controller::Agent` is active, `SetActivePage` is viewer-allowed ONLY if `active_page` is NOT used as an implicit write target by agents (agents must pass `page` or `parent`, or `active_page` for agent writes uses `Session`'s `control_page`!). Even cleaner: store `EditorState.active_page` (rendered page) AND `agent_page` (defaults to `active_page` at `acquire`, updated when the agent dispatches `SetActivePage`). Then user browsing Page 2 NEVER hijacks an agent creating root nodes on Page 1! **Zero race, full viewer freedom!**

### 3.4 Cross-Page Components, Delete Guard & Undo Across Page Switches

1. **Cross-page component references:**
   - A main component on Page A (`"Components"`) can be instantiated on Page B (`"Design"`).
   - `Layers` panel `Components` list (`bridge.rs:172-177 [V]`) already scans `s.document.nodes.values()` across the whole document — show the page badge next to each component name!
   - `Go to Main Component` (`src/store/editor.ts:241-244 [V]`) dispatches `[SetActivePage { page_id: main_page }, SetSelection { ids: [main.id] }, ZoomToFit { ids: [main.id] }]` — seamlessly jumping across pages, even in viewer mode!
   - **Cross-page `MoveNodes`:** Moving a node to `parent: Some(p)` on another page (or `parent: None, page: Some(target_page)`) detaches from old page's `roots` (or old parent) and attaches to target page. If moving a main component across pages, all instances stay valid with zero ID changes!
2. **U7 Delete-Page-Containing-Main Guard:**
   - Deleting a page (`DeletePage { id }`) rejects if `doc.pages.len() == 1` (`Validation { path: "page" }`, `"cannot delete the last page"`).
   - `DeletePage` collects all root subtrees on that page and runs the **exact same `Document::guard_delete(&page.roots)`** (`components.rs:79-106 [V]`): if the page contains any main component that has a live `Instance` on *another* page, reject with `Validation { path: "component" }` naming the blocking instance (and its page)! If all instances live on the same deleted page, deletion succeeds cleanly.
   - All nodes on the deleted page are removed from `doc.nodes` and added to `doc.retired` (same as `DeleteNodes`).
3. **Undo / Redo Across Page Switches:**
   - Every `Entry` records `pages_before/after` (when page list/roots/names/backgrounds/modes change) AND `hint_page: Option<PageId>` (the page where the edit occurred).
   - When the user switches from Page 1 to Page 2 and presses `Cmd+Z`:
     - `Entry::restore` swaps all affected `Arc<Node>`s and `pages` regardless of `active_page` (document-wide undo stack, matching Figma `[U]`).
     - If `entry.hint_page` differs from `draft.state.active_page` and still exists after restore, **auto-switch `active_page` to `hint_page`** so the user immediately sees what Undo changed instead of wondering why nothing happened on Page 2!
   - *Alternative:* per-page undo stacks. Rejected because cross-page edits (editing a Main on Page 1 propagates to Instances on Page 2; moving a node across pages; deleting a page; editing a global Variable) span multiple pages and break per-page stacks.
4. **Commands & Queries:**
   - Document commands (undoable, default-deny gate): `create_page { id?, name?, index?, background? }`, `delete_page { id }`, `rename_page { id, name }`, `reorder_page { id, index }`, `set_page_background { id, color? }`, `move_nodes` gains optional `page: Option<PageId>` (when `parent: None`).
   - Editor command (`changes_view`): `set_active_page { id }`.
   - Queries: `get_document { depth?, page? }` returns `{ id, name, version, rev, active_page, pages: [{ id, name, background, children }] }` (when `page` is given, returns that page's tree; when omitted, returns all pages). `query_nodes` gains optional `page: Option<PageId>` (defaults to active page, or `"*"` / `all_pages: true` for whole document). `node(id)` works globally and adds `page_id: PageId` to `NodeInfo`! Note: `Scene::build` computes full geometry for the active page; for `node(id)` on an inactive page, either compute on-demand from `doc` or cache inactive-page geometry lazily on query (keeping hot-path `Scene::build` strictly active-page only!).

---

## 4. Pillar 8 — Variables & Modes + Component Sets / Variants & Properties (Deep Design #2)

### 4.1 Design Tokens / Variables & Modes

**First-principles constraints:**
1. Variables have typed values: `Color(String /* #rrggbbaa */) | Number(f64) | String(String) | Boolean(bool)` plus `Alias(VariableId)` pointing to another variable of matching resolved type (supporting semantic -> primitive token layers like `surface/primary -> gray/900`).
2. Variables live in `VariableCollection { id, name, modes: Vec<VariableMode { id, name }>, default_mode: ModeId, variables: Vec<VariableId> }`.
3. Mode switching happens at **Page** or **Frame / Instance** scope via `mode_overrides: BTreeMap<CollectionId, ModeId>`, inherited down the tree (closest ancestor override wins; fallback is `collection.default_mode`).
4. Bindings attach a `VariableId` to specific node properties (`bindings: BTreeMap<BindTarget, VariableId>`), covering:
   - Colors: `FillColor(usize)`, `StrokeColor`, `EffectColor(usize)`
   - Numbers: `Width`, `Height`, `MinWidth`, `MaxWidth`, `MinHeight`, `MaxHeight`, `CornerRadius(usize)` (0..4 or all), `Opacity`, `StrokeWidth`, `FontSize`, `LineHeight`, `LetterSpacing`, `LayoutGap`, `LayoutCounterGap`, `LayoutPadding(usize)` (0..4)
   - Strings: `TextContent`
   - Booleans: `Visible`

**Resolution Options:**
| Aspect | Option A: Normalize Write-Back Pass (Recommended) | Option B: Snapshot-Time Resolution in `Scene::build` |
|---|---|---|
| **Mechanism** | `Document::normalize` resolves all `bindings` using the inherited `ModeStack` and writes resolved values into `node.props` (without recording instance overrides). | `Node.props` holds fallback literals; `Scene::build` evaluates `bindings` when constructing `DisplayItem`. |
| **Auto Layout & Text** | **Exact:** `layout::run` and `TextService` see resolved `gap`, `padding`, `width`, `font_size`, `content`, `visible` automatically! | **Broken or duplicated:** `layout::run`, `fit_groups`, `path::refit`, `hit_test`, and `get_node` would all have to duplicate variable resolution! |
| **Agent truth (D18)** | `get_node` returns real resolved values AND `bindings` metadata; matches D18 ("one truth"). | `get_node` returns stale unbound values unless augmented with synthetic resolved fields. |
| **Mode switch cost** | Rewrites only bound nodes (O(bound nodes) via `DocIndex.bound_nodes`), preserving `Arc::ptr_eq` on all unbound nodes. | Rebuilds whole `Scene` anyway. |
| **Unbind behavior** | Removing a binding leaves the last resolved value in place (exact Figma behavior `[U]`). | Reverts to potentially stale old literal. |
| **Undo** | Changing a variable value or switching a frame's mode is one atomic undo entry (`Entry` adds `variables: Option<[Arc<VariableStore>; 2]>`). | Same, except mode switch wouldn't diff resolved geometry for layout. |

**Recommendation: Option A (Normalize Write-Back Pass).**
Store `variables: Arc<VariableStore>` on `Document` (O(1) clone when unchanged; `Entry` swaps `Option<[Arc<VariableStore>; 2]>`).
- **Alias cycle detection:** Validate on every variable edit that alias chains terminate within `MAX_ALIAS_DEPTH = 16` and match `VariableType`, else reject with `Validation { path: "variable" }`.
- **Delete guard:** Deleting a variable that is referenced by an alias or node binding either fails with `Validation { path: "variable" }` or detaches bindings (leaving last resolved values) — see §12 U-M2-7 (recommend **detach bindings on delete** by default, reject deleting a collection's last mode).
- **Direct edit on a bound property:** Dispatching `update_node` on a bound property automatically **unbinds** that property (just like Figma `[U]`) so manual edits are never silently overwritten by the next `normalize`!

### 4.2 Component Sets, Variants & Component Properties

**Options for Component Sets / Variants:**
- **Option A — `ComponentSet` Frame container holding Variant Main `Frame`s (Figma model, Recommended):**
  - A `Frame` can carry `component_set: Option<ComponentSetDef { description, variant_axes: Vec<VariantAxis { name, values: Vec<String> }>, properties: BTreeMap<PropId, ComponentPropDef> }>`.
  - Its direct children MUST be Main Component `Frame`s (`component: Some(ComponentDef { variant_values: BTreeMap<String, String>, .. })`), each with a unique combination of `variant_values` across `variant_axes`.
  - Standalone Main Components (outside a Component Set) can also define `ComponentDef.properties: BTreeMap<PropId, ComponentPropDef>` (Boolean, Text, InstanceSwap).
  - **Instance side:** `NodeKind::Instance` keeps `component: NodeId` (pointing to the active variant Main `Frame`!) and adds `prop_values: BTreeMap<PropId, ComponentPropValue>` (plus `variant_set` is derived via `nodes[component].parent`).
  - **Variant switching (`set_instance_variant { id, values }`):** Resolves the target child Main ID in the Component Set matching `values`, switches `Instance.component = new_variant_id`, and runs Pass 4!
  - **Override preservation across variant switch (Crucial!):** In M1d, `Instance.overrides` is keyed by source `NodeId` (`components.rs:188 [V]`), which differs between Variant A's label (`n10`) and Variant B's label (`n25`). To preserve overrides (e.g., edited button label text) across variant switches, add a deterministic **slot matching rule**:
    1. First match by explicit `prop_bindings` (Text / Boolean / InstanceSwap properties survive variant swaps 100% deterministically via `PropId`!).
    2. For raw overrides not bound to a Component Property, remap `overrides` keys from old variant descendants to new variant descendants matching the same `(name, kind.tag(), structural_path_index)` when unambiguous!
  - *Strength:* Zero new `NodeKind` variants! Every variant is a real editable `Frame` on the canvas arranged inside the Component Set (dashed purple border in overlay), fully compatible with existing `CreateInstance`, `DetachInstance`, `ResetOverrides`, `Go to Main`, Auto Layout, and D17 materialized instances.
- **Option B — Single Main Component with hidden variant branches:**
  - *Cost:* Variants aren't simultaneously visible/editable on canvas; breaks WYSIWYG canvas editing and forces a new branch-editor UI mode.
- **Recommendation: Option A.**

**Component Properties (Boolean, Text, InstanceSwap):**
```rust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ComponentPropDef {
    Boolean { name: String, default: bool },
    Text { name: String, default: String },
    InstanceSwap { name: String, default: NodeId, #[serde(default)] preferred: Vec<NodeId> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ComponentPropValue {
    Boolean { value: bool },
    Text { value: String },
    InstanceSwap { component: NodeId },
}
```
- Descendant nodes inside a Main Component bind to component properties via `prop_bindings: BTreeMap<PropTarget, PropId>` (`PropTarget = Visible | TextContent | InstanceComponent`).
- **InstanceSwap in Pass 4:** When a nested `Instance` inside a Main Component has `prop_bindings[InstanceComponent] = prop_id`, Pass 4 substitutes `Instance.component = instance_prop_value.component` (checking cycle/depth `<= 48` via `instance_order`!) and materializes the swapped component's subtree cleanly!

### 4.3 Unified `Document::normalize` Pass Order (M2a–M2d)

Combining R12 incremental indexing, Variables & Modes, Component Sets/Variants/Properties, Auto Layout, Paths, and Groups yields one deterministic, `Arc::ptr_eq`-idempotent pipeline:

```
Document::normalize_checked(dirty, measure):
  1. Fast path check (DocIndex):
     If !structural_dirty && no_var_or_mode_change && all dirty are leaf source nodes:
       -> O(fan-out) direct copy update via DocIndex.source_to_copies (3.5 µs @ 10k [V])
       -> run dirty-scoped settle only if touched trees have layout/groups/text/paths
       -> return
  2. Full / scoped pipeline:
     - Pass 4a (Component & Variant Sync):
         Topological `instance_order` (respecting InstanceSwap targets + cycle check <= 48).
         Sync structure, apply Component Properties (Boolean/Text/InstanceSwap), overlay local `overrides`, propagate `bindings`.
         If an enclosing main depends on an unsettled nested instance, flush steps 3+4 for that subtree first (`unsettled` pattern [V components.rs:470-477]).
     - Pass 5 (Variable & Mode Resolution):
         Skip immediately if `doc.variables.is_empty()` or `DocIndex.bound_nodes.is_empty()` (O(1) zero overhead!).
         Otherwise walk active/affected pages top-down maintaining `ModeStack` (collection default -> Page.mode_overrides -> Frame/Instance.mode_overrides).
         Resolve `bindings` (with alias cycle check <= 16) and write into `node.props` (never mutating `overrides`).
     - Pass 3 (Path refit) -> Pass 0 (Text measure + rich spans) -> Loop (<= MAX_DEPTH): Pass 1 (Auto Layout) + Pass 2 (Group fit).
     - Restore pre-sync `Arc<Node>` pointers where final `(parent, props)` match (ONLY captured on trees containing layout frames or groups!).
```
**Idempotence invariant:** Running `normalize_checked` a second time leaves every node `Arc::ptr_eq`, and every pass runs inside the single locked `Session::dispatch` transaction so undo captures exact final `Arc<Node>` snapshots automatically.

---

## 5. Real Crate & Lockfile Probe (SVG & Full M2 Dependency Plan)

### 5.1 Isolated Probe Results (`[V]`)

Executed offline against exact copies of `/Users/gaowanqiu/Develop/kyanbasu/Cargo.lock` (421 pkgs) and `ext/kyanbasu-native/Cargo.lock` (396 pkgs) using `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m2-plan/scratch/neon/probe_lockfiles.py` and `/Users/gaowanqiu/.t3/flow-runs/kyanbasu-m1a/scratch/opus/scripts/lockdiff.py` on `rustc 1.100.1`:

| Candidate (added to `kyanbasu-core`) | Root `Cargo.lock` | Native `Cargo.lock` | Third-party `DEPS-CHANGED` | `wgpu` | Compile & Functional Test (`[V]`) |
|---|---|---|---|---|---|
| `baseline` (no change) | `421 -> 421` (`+0/-0`) | `396 -> 396` (`+0/-0`) | None | `['30.0.2']` | Exact zero-diff baseline |
| `roxmltree = "=0.21.3"` | `421 -> 421` (`+0/-0`) | `396 -> 396` (`+0/-0`) | None (`kyanbasu-core` only) | `['30.0.2']` | Already locked via `fontique 0.14.0` |
| **`roxmltree = "=0.21.3"` + `svgtypes = "=0.16.2"`** | **`421 -> 422` (`+1/-0`)** | **`396 -> 397` (`+1/-0`)** | **None (`kyanbasu-core` only)** | **`['30.0.2']`** | **PASS (`0.21s`): parses `<rect>`, `<circle>`, `<path>`, `<text>`, `url(#g1)`, `rgba()`, `rebeccapurple`, transform lists** |
| `usvg = "=0.48.1"` (`default-features = false`) | `421 -> 430` (`+9/-0`) | `396 -> 405` (`+9/-0`) | None (`kyanbasu-core` only) | `['30.0.2']` | **PASS (`0.92s`), BUT silently drops `<text>` (`n=3` not `4`) & flattens `<rect>`/`<circle>` to raw paths** |
| `usvg = "=0.48.1"` (`features = ["svgz"]`, no defaults) | `421 -> 430` (`+9/-0`) | `396 -> 405` (`+9/-0`) | None (`kyanbasu-core` only) | `['30.0.2']` | `flate2 1.1.11` already locked; same `<text>`/primitive loss |
| `usvg = "=0.48.1"` (default features) | `421 -> 437` (`+16/-0`) | `396 -> 412` (`+16/-0`) | **`parley_engine 0.14.0 ['harfrust 0.16.2']`** | `['30.0.2']` | **REJECTED:** pulls duplicate `harfrust 0.12.0`, `fontdb 0.24.0`, `fontconfig-parser`, `xmlwriter`, etc., AND outlines `<text>` to paths |

**Exact added crates per option (`[V]`):**
- `roxmltree + svgtypes`: `ADDED svgtypes 0.16.2` (reuses already-locked `roxmltree 0.21.3`, `kurbo 0.13.2`, `siphasher 1.0`). Zero `unsafe` (`#![forbid(unsafe_code)]`), Linebender-maintained alongside `kurbo` and `parley`.
- `usvg_minimal`: `arrayref 0.3.9`, `data-url 0.3.2`, `float-cmp 0.9.0`, `pico-args 0.5.0`, `simplecss 0.2.2`, `strict-num 0.1.1`, `svgtypes 0.16.2`, `tiny-skia-path 0.12.0`, `usvg 0.48.1`.

### 5.2 Complete Zero-Conflict Dependency Plan for All of M2

| Phase | Pillar | New Crate(s) | Lockdiff Impact |
|---|---|---|---|
| **M2a** | M1 debt + Multi-Page + Desktop Ergonomics (clipboard/drop/context menu) | **None** (`nsh-core 0.10.1` already provides `SetClipboard*`, `ReadClipboard*`, `onFileDrop` `[V nsh-core-0.10.1/src/core/commit.rs:568-573, drag.rs:8-9]`) | `added=0, removed=0` |
| **M2b** | Smart Guides, Snapping, Rulers, Layout Grids + Multi-Effects, Blend Modes, Flip, Constraints | **None** | `added=0, removed=0` |
| **M2c** | Rich Text Spans & Color Emoji + SVG Export/Import & Export Presets | `roxmltree = "=0.21.3"` (already locked) + **`svgtypes = "=0.16.2"`** (in `kyanbasu-core`) | **`added=1, removed=0`**, 0 third-party `DEPS-CHANGED`, single `wgpu 30.0.2` `[V]` |
| **M2d** | Variables & Modes + Component Sets / Variants & Properties | **None** | `added=0, removed=0` |

**Total across all of M2: 1 added crate (`svgtypes 0.16.2`), 0 removals, 0 version moves, 0 third-party `DEPS-CHANGED`, single `wgpu 30.0.2`.** (Fallback if user demands 0 added crates: `roxmltree = "=0.21.3"` only + ~400 lines of own SVG color/transform/length parser.)

---

## 6. Architecture for Pillars 3–7

### 6.1 Pillar 3 — Desktop Editing Ergonomics (M2a)

1. **System Clipboard Copy / Cut / Paste of Nodes:**
   - **Verified nsh capability (`[V]`):** `nsh-core 0.10.1` exposes `SetClipboard`, `SetClipboardItem`, `ReadClipboard`, `SetClipboardImage`, `ReadClipboardImage`, `ReadClipboardFiles` (`commit.rs:568-573`), gated on `self.access.allows_clipboard()` (`access.rs:2915`). `nsh.json` currently has **no** `"access"` key (`[V nsh.json:1-21]`), so M2a must add `"access": { "clipboard": true }` (verify exact key schema in `nsh-core` / `nsh check` before editing).
   - **Wire format:** Serialize selected top-level subtrees into a versioned JSON payload `{ "format": "kyanbasu-clipboard", "version": 1, "source_doc": doc.id, "nodes": [...], "images": { sha256: base64 } }` written to the clipboard as a custom MIME/UTI type (`application/x-kyanbasu-nodes+json`) via `SetClipboardItem` (or base64 HTML comment / marker fallback if custom UTI is unavailable in `nsh 0.10.1` — Architect #2's nsh probe confirms exact `nsh 0.10.1` multi-format support `[U]`).
   - **Core commands:**
     - `copy_nodes` is a pure query (`Session::serialize_clipboard(ids) -> ClipboardPayload`) — read-only, works even in viewer mode!
     - `paste_nodes { payload, parent?, page?, offset?: Point }` is an undoable `Command` (default-deny gate): allocates fresh `NodeId`s, remaps internal `parent`/`children` links, keeps `Instance.component` if the main exists in the destination document (otherwise auto-detaches to a `Frame` when pasting across different `.kyan` files!), merges embedded `images` into `ImageStore` outside the lock, and offsets pasted roots by `(+16, +16)` (or centers at cursor / viewport center when pasting to another page).
     - `Cut` = `serialize_clipboard` + `DeleteNodes` (blocked on `!canEdit()`).
   - **Smart paste priority (`Cmd+V` on canvas, disabled when `<InlineSink>` or Inspector input is focused!):**
     1. Kyanbasu node payload -> `paste_nodes`
     2. SVG text (`<svg ...>`) -> `import_svg` (once M2c lands)
     3. Image bytes (`ReadClipboardImage` PNG/TIFF->PNG) or image file paths (`ReadClipboardFiles`) -> async `import_image` centered in viewport
     4. Plain text -> `CreateNode { kind: Text }` at viewport center (optional; see §12 U-M2-3).
2. **Finder Drag-Drop Images (and `.svg` in M2c):**
   - Attach `onFileDrop` on `<Canvas>` (or its container `<View>` in `App.tsx`) using `nsh-core`'s file-drop API (`[V drag.rs:8-9]`, exact coordinates/payload verified by Architect #2).
   - Gate on `canEdit()` (ignore drops while an agent controls). Filter `.png`/`.jpg`/`.jpeg` (and `.svg` in M2c), decode via the M2a async `import_image` helper, and place at the drop point converted via `camera.view_to_world` (staggering multiple dropped files by `(+24, +24)`).
3. **Right-Click Canvas Context Menu:**
   - Core adds `InputEvent::ContextMenu { x, y }` (or secondary `PointerDown { button: Secondary }`) so right-click selects an unselected node under cursor (without clearing a multi-selection if right-clicking inside it) and projects context-aware menu actions.
   - UI renders native context menu (if `nsh 0.10.1` exposes `ContextMenu` / `Menu.popup` `[U]`) or an anchored overlay menu popover positioned at `(x, y)` clamped to viewport.
   - Items: Cut, Copy, Paste, Duplicate, Delete, Bring Forward / Send Backward / Bring to Front / Send to Back, Group / Ungroup, Create Component / Detach Instance / Reset Overrides / Go to Main, Flip Horizontal/Vertical (M2b), Export… (M2c). Every mutating item disables on `!canEdit()`.

### 6.2 Pillar 4 — Smart Guides, Snapping, Rulers & Layout Grids (M2b)

1. **Smart Guides & Snapping (`crates/kyanbasu-core/src/tools.rs`, `snapshot.rs`):**
   - Pure-core snap solver invoked during `Select` move, single-node resize, and shape creation (skipped while holding `Cmd`/`Meta`, matching Figma `[U]`; configurable via view-only `EditorState.snap_enabled: bool`, default `true`).
   - **Snap targets (active page, visible non-selected siblings + parent bounds, plus Frame layout grid lines):** left, horizontal-center, right, top, vertical-center, bottom edges; tolerance `5.0 / camera.zoom` world points.
   - **Equal-spacing hints:** When moving a node between or adjacent to siblings along an axis, detect matching inter-AABB gaps (within tolerance) and emit `SpacingHint { from: Point, to: Point, distance: f64 }`.
   - **Overlay:** Add `Overlay.guides: Vec<GuideLine { a: Point, b: Point, kind: Align | Spacing }>` and `Overlay.measurements: Vec<MeasureBadge { pos: Point, text: String }>`, rendered in the 1× overlay pass (excluded when `DrawOptions.overlays == false`). Zero document mutations, zero undo entries.
2. **Canvas Rulers:**
   - View-only editor toggle `SetShowRulers { show: bool }` (`Shift+R`, `View -> Rulers`, `changes_view() = true`).
   - Rendered as crisp 20 pt horizontal/vertical strips framing `<Canvas>` (either lightweight TSX/Canvas overlay synced to `toolCamera` signal, or GPU overlay pass with tick marks at adaptive 1/2/5×10^k intervals — **GPU overlay avoids TSX re-layout during 60 fps pan/zoom `[U]`**, with subtle screen-space tick labels from the existing glyph atlas!).
   - Optional user-placed ruler guides (`Page.guides: Vec<RulerGuide { axis: Horizontal | Vertical, position: f64 }>`) snap-eligible and persisted on `Page` (see §12 U-M2-4).
3. **Frame Layout Grids (`layout_grids: Vec<LayoutGrid>`):**
   - Persisted on `NodeKind::Frame` (default empty, omitted on save):
     ```rust
     #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
     #[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
     pub enum LayoutGrid {
         Grid { size: f64, color: String, #[serde(default = "yes")] visible: bool },
         Columns { count: u32, gutter: f64, margin: f64, alignment: GridAlign, width: Option<f64>, color: String, #[serde(default = "yes")] visible: bool },
         Rows { count: u32, gutter: f64, margin: f64, alignment: GridAlign, height: Option<f64>, color: String, #[serde(default = "yes")] visible: bool },
     }
     ```
   - Rendered inside the Frame's analytic clip chain during the overlay pass (so `overlays: false` PNG/SVG exports exclude layout grids cleanly, while canvas view shows them with `Shift+G` toggle `SetShowLayoutGrids`). Never hit-tested.

### 6.3 Pillar 5 — Multi-Effects, Blend Modes, Flip & Classic Constraints (M2b)

1. **`effects: Vec<Effect>` Stack (Schema v7):**
   - **Options:** (A) Replace `shadow`, `layer_blur`, `background_blur` on `NodeInit` with `effects: Vec<Effect>` (`DropShadow`, `InnerShadow`, `LayerBlur`, `BackgroundBlur`) in `.kyan` v7, migrating v6's 3 fields into `effects` inside `v6_to_v7`, while keeping `NodePatch` / `PaintEdit` backward-compatible shims OR adding `EditEffect` command; vs (B) Keep the 3 old fields *and* add `extra_effects`.
   - **Recommendation: Option A (`effects: Vec<Effect>` as the single canonical model in v7).** Avoids dual-source-of-truth bugs in overrides, Inspector, SVG export, and Variables! `v6_to_v7` deterministically converts non-null `shadow` / `layer_blur` / `background_blur` into `effects` entries; `effects` cap `<= 16` per node to bound GPU pass cost (`Validation { path: "effects" }`).
   - **Inner Shadow rendering:** In `effects.rs` / `effects.wgsl`, render node alpha mask `M`, invert (`1 - M.a`), shift by `(x, y)` in local space, apply separable `spread` + Gaussian `blur`, tint by `color`, and clip strictly inside `M` (`result * M.a`) composited *over* fills and *under* strokes! Rect/rounded-rect analytic fast-path possible later, unified mask+blur path works identically on Rect, Ellipse, Path, Text, and Image nodes.
2. **Layer Blend Modes (`blend_mode: BlendMode` on `NodeInit`, default `Normal`):**
   - Standard W3C Compositing & Blending Level 1 set (16 modes): `Normal`, `Darken`, `Multiply`, `ColorBurn`, `Lighten`, `Screen`, `ColorDodge`, `Overlay`, `SoftLight`, `HardLight`, `Difference`, `Exclusion`, `Hue`, `Saturation`, `Color`, `Luminosity` (plus `PassThrough` default for `Group`/`Frame`/`Instance` so un-isolated children blend directly against the parent backdrop!).
   - **Rendering:** Any non-`Normal`/`PassThrough` node triggers `T_scene` (`Op` graph already built in M1c `[V architecture.md:665]`), renders into a pooled layer surface, copies the overlapping `T_scene` destination region, and executes a premultiplied-alpha W3C blend composite shader in `effects.wgsl` (handling un-premultiply -> blend `B(Cb, Cs)` -> Porter-Duff source-over re-composite -> premultiply, clamping `rgb <= a`). Zero extra render passes for `Normal` scenes!
3. **`flip_x: bool`, `flip_y: bool` on `NodeInit`:**
   - **Transform math (CRITICAL catch from `geometry.rs:94-96 [V]`):**
     - `local(n) = T(x + w/2, y + h/2) * R(θ) * S(sx, sy) * T(-w/2, -h/2)` where `sx = if flip_x { -1. } else { 1. }`, `sy = if flip_y { -1. } else { 1. }`.
     - **Verified hazard:** Current `Affine::rotation_deg(self)` (`self.b.atan2(self.a)`) returns `180°` when `flip_x = true, θ = 0`!
     - **Fix:** Add `Affine::scale(sx, sy)`, `Affine::determinant()`, and `Affine::decompose_rigid_flip() -> (rotation_deg, flip_x, flip_y)` (when `det < 0`, reflect X before `atan2` so `flip_x` composes cleanly under `move_nodes preserve_world`, `rotate_nodes`, `ungroup_nodes`, and `NodeInfo`).
     - **Verified GPU safety (`[V scene.rs:105]`):** `primitive: Default::default()` uses `cull_mode: None`, so negative-determinant `xform` mirrors SDF shapes, `lyon` paths, and glyphs without backface culling! (Verify `fwidth` and `stroke` / `clipCoverage` under negative determinant in M2b offscreen Metal pixel tests `[U]`.)
   - Commands: `flip_nodes { ids, axis: horizontal | vertical }` (flips about selection centre for multi-selection, toggling `flip_x`/`flip_y` and orbiting positions, or `update_node { flip_x, flip_y }`). UI: Inspector flip buttons + `Arrange -> Flip Horizontal` (`Shift+H`) / `Flip Vertical` (`Shift+V`).
4. **Classic Constraints (`constraints: Constraints` on `NodeInit`):**
   - `Constraints { horizontal: Left | Right | LeftRight | Center | Scale, vertical: Top | Bottom | TopBottom | Center | Scale }` (defaults `Left`, `Top`; omitted on save when default).
   - **Strict interaction rule with Auto Layout:** Constraints apply **ONLY** to direct children of a **non-auto-layout** `Frame` (or `LayoutPositioning::Absolute` children inside an auto-layout `Frame`) when that parent `Frame`'s `width` or `height` changes via `UpdateNode` (or canvas resize drag).
   - **Exact implementation:** When `UpdateNode` changes a `Frame`'s `(old_w, old_h) -> (new_w, new_h)` (and `layout.is_none()` or child is `Absolute`, and `!ignore_constraints`), apply classic constraint deltas to each direct child in `Document::apply` before `normalize`:
     - `Left`/`Top`: unchanged
     - `Right`/`Bottom`: `pos += (new_parent - old_parent)`
     - `LeftRight`/`TopBottom`: `size = (size + (new_parent - old_parent)).max(0.01)` (respecting `min_*`/`max_*`)
     - `Center`: `pos += (new_parent - old_parent) * 0.5`
     - `Scale`: `pos *= ratio; size = (size * ratio).max(0.01)` (guard `old_parent > 0`).
   - Holding `Cmd` while resizing a Frame on canvas passes `ignore_constraints: true` on `UpdateNode` (Figma behavior `[U]`).

### 6.4 Pillar 6 — Rich Text Spans & Color Emoji (M2c)

1. **Rich Text Spans (`spans: Vec<TextSpan>` on `NodeKind::Text`):**
   - Base text fields (`font_family`, `font_size`, `font_weight`, `line_height`, `letter_spacing`, `fills`) remain the default style so all M0/M1 text nodes are 100% compatible with `spans: []`.
   - `TextSpan { start: usize, end: usize, style: TextSpanStyle }` using **half-open Unicode scalar offsets `[start, end)`** (exact same coordinate system as `EditText` `[V document.rs:430]`!).
   - `TextSpanStyle`: all-optional `font_family`, `font_size`, `font_weight`, `italic: Option<bool>`, `underline: Option<bool>`, `strikethrough: Option<bool>`, `letter_spacing`, `color: Option<String>` (`#rrggbbaa`).
   - **Span normalization & edit tracking:**
     - `spans` are kept non-overlapping, sorted by `start`, merged when adjacent spans have identical `TextSpanStyle`, and pruned when empty (`start == end`).
     - `EditText { id, start, end, text }` automatically shifts/splits/expands spans: characters inserted at `start` inherit the preceding span's style (or the containing span's style); deleted ranges shrink/remove covered spans.
     - New command: `style_text_range { id, start, end, style: TextSpanStylePatch }` (also callable from Inspector while a range is selected in `<InlineSink>`, or directly by agents without an inline session!).
   - **Parley 0.14 integration (`[V text.rs:137-164]`):** `TextService::shaped` already uses `layout_cx.ranged_builder(&mut self.font_cx, content, 1.0, false)`! Convert scalar `[start, end)` to UTF-8 byte ranges and call `b.push(StyleProperty::..., byte_range)` — including `StyleProperty::Brush(rgba)` (`parley`'s `Brush` is ALREADY `[u8; 4]` at `text.rs:11 [V]`!!), `FontStyle::Italic`, `Underline(true)`, `Strikethrough(true)`, `FontWeight`, `FontSize`, `FontFamily`. Emit underline/strikethrough decoration rects in `TextLayout` alongside `runs`.
2. **Color Emoji Rendering (`kyanbasu-render/src/atlas.rs`, `scene.wgsl`):**
   - **Atlas architecture:** Maintain two atlas page pools in `Atlas`:
     - Alpha pages (`TextureFormat::R8Unorm`, existing, for monochrome outline glyphs).
     - Color pages (`TextureFormat::Rgba8Unorm`, new, allocated lazily only when a color glyph is rasterized!).
   - **Swash rasterization:** In `atlas.rs`, pass `[Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit), Source::Outline]` to `swash::scale::Render::new(...)`. When `image.content == swash::scale::Content::Color`, premultiply straight RGBA pixels (note: `Apple Color Emoji` SBIX PNG strikes decode as straight RGBA `[U — Architect #3 probes exact swash output]`) and pack into a color `Rgba8Unorm` page.
   - **Shader & stream:** Add a `GLYPH_COLOR` instance kind (or flag in `Instance`) in `stream.rs` / `scene.wgsl`. For `GLYPH_COLOR`, sample `textureSample(atlas, sampler, uv)` directly as premultiplied RGBA multiplied by `instance.opacity` (instead of tinting by text fill color). Preserve exact painter-order interleaving with monochrome glyphs on the same line!

### 6.5 Pillar 7 — SVG Export & Import + Export Presets (M2c)

1. **SVG Export (`crates/kyanbasu-core/src/svg/export.rs`):**
   - Pure Rust deterministic XML writer (zero external crates; lives in `kyanbasu-core`, no GPU required!).
   - **Mapping:**
     - Root `<svg xmlns="http://www.w3.org/2000/svg" width="..." height="..." viewBox="...">` cropped to `Region::Node { id, padding }` or `Region::Rect` or active page bounds.
     - `Frame` / `Instance` (`clip_content`): `<g clip-path="url(#clipN)">` + `<clipPath>` with `<rect rx=.../>` (or per-corner `<path>` when corners differ).
     - `Rectangle`: `<rect>` (or `<path>` for asymmetric corner radii), `Ellipse`: `<ellipse>`, `Path`: `<path d="..." fill-rule="..."/>`, `Group`: `<g>`.
     - `Text`: `<text>` with `<tspan>` per line/rich span (preserving editable SVG text!) plus optional `outline_text: bool` flag.
     - `Paint`: `Solid` -> hex + `fill-opacity`, `LinearGradient`/`RadialGradient` -> `<defs>` gradient, `Image` -> `<pattern>` / `<image href="data:image/png;base64,..."/>`.
     - `effects`: DropShadow / InnerShadow / LayerBlur -> `<filter>` primitives (`feDropShadow` / `feGaussianBlur` / `feComposite`); `blend_mode` -> `style="mix-blend-mode:..."`; `transform` -> `matrix(a b c d e f)`.
   - **MCP tool:** `export_svg { region, path? }` returning `{ svg, width, height, rev }` (with the exact same `AgentKind::Acp` `path` -> `user_only` guard as `export_png` `[V kyanbasu-agent/src/tools.rs:395]`).
2. **Export Presets (`exports: Vec<ExportPreset>` on `NodeInit`):**
   - `ExportPreset { format: ExportFormat /* Png | Svg */, scale: f64 /* 0.5..=8.0, ignored for Svg */, suffix: String /* e.g. "@2x" */ }` (capped at `<= 16` presets per node, omitted on save when empty).
   - Inspector `Export` section: add/remove presets, preview filename (`{name}{suffix}.{ext}`), `Export…` button picking a target directory (or single file when 1 preset) and writing all presets asynchronously off the UI thread.
   - MCP tool: `export_presets { ids, directory }` (external agents with `begin_work` only; `AgentKind::Acp` gets `user_only`).
3. **SVG Import (`crates/kyanbasu-core/src/svg/import.rs`):**
   - Powered by `roxmltree = "=0.21.3"` (already locked) + `svgtypes = "=0.16.2"` (`added=1`, `[V §5.1]`) + `kurbo::BezPath::from_svg` (already in core).
   - **Element mapping:** `<svg>` -> `Frame` (sized to `viewBox` or `width`/`height`, `clip_content: true`); `<g>` -> `Group`; `<rect>` -> `Rectangle` (mapping `rx`/`ry` to `corner_radius`); `<circle>`/`<ellipse>` -> `Ellipse`; `<line>`/`<polyline>`/`<polygon>`/`<path>` -> `Path` (canonicalized through `kurbo::BezPath`); `<text>`/`<tspan>` -> `Text` (with rich spans); `<defs>` `<linearGradient>`/`<radialGradient>`/`<clipPath>`/`<use>` resolved with cycle & depth cap (`MAX_USE_DEPTH = 16`).
   - **Transforms:** Parse `svgtypes::TransformListParser` into `Affine`; decompose rigid+flip into `(x, y, width, height, rotation, flip_x, flip_y)`, and bake non-uniform scale or skew into `Path` coordinates (converting primitives to `Path` if skewed) so Kyanbasu's skew-free transform model stays exact!
   - **Hard safety caps:** `MAX_SVG_BYTES = 16 MiB`, `MAX_SVG_NODES = 10_000`, `roxmltree` rejects DTD entity expansion (billion-laughs safe by default `[V roxmltree]`).
   - **Entry points:** `import_svg { data?, path?, name?, parent?, page?, x?, y? }` MCP/CLI tool (matching `import_image` with `AgentKind::Acp` `path` -> `user_only` guard!), `Insert -> SVG…`, Finder `.svg` drag-drop, and pasting `<svg>` text from clipboard!

---

## 7. Phase Plan (M2a – M2d)

Following M1's proven schema-per-phase discipline (`D8`: one schema bump + one pre-bump migration fixture per phase):

| Phase | Schema | Pillars & Scope | Depends On | Lockdiff | Key Acceptance Gates |
|---|---|---|---|---|---|
| **M2a** | **v6** (`m1d-v5.kyan`) | **Foundation, Tech Debt, Multi-Page & Desktop Ergonomics:** R12 dirty-source `DocIndex` (`<= 0.5 ms` 10k normalize), async `import_image`/`load_image`, 4 M1d review fixes; Multi-Page (`pages: Vec<Page>`, cross-page components, U7 page delete guard, per-page views, undo page-hint); System clipboard copy/cut/paste nodes + paste image + Finder drag-drop + right-click context menu | M1 (`93e6c94`) + §12 U-M2-1..U-M2-3 | `+0 / -0` (frozen!) | 4 gates green; `m0-v1`..`m1d-v5` migrate cleanly; `components_10k` normalize `<= 0.5 ms` release; cross-page component + clipboard + drop + context menu tests |
| **M2b** | **v7** (`m2a-v6.kyan`) | **Precision Layout & Advanced Visuals:** Smart guides, snapping, equal-spacing hints, canvas rulers, Frame layout grids; unified `effects` stack (multi drop shadow, inner shadow, layer/backdrop blur), 16 layer Blend Modes, `flip_x`/`flip_y` + `Affine` flip decomposition, classic Constraints | M2a (active page for guides/snapping) + §12 U-M2-4..U-M2-5 | `+0 / -0` (frozen!) | Offscreen Metal pixel tests for inner shadow, blend modes, flip_x/flip_y, layout grids; Constraints + smart guide core input tests; `v6 -> v7` migration |
| **M2c** | **v8** (`m2b-v7.kyan`) | **Rich Typography & Vector Interop:** Rich text spans (`spans: Vec<TextSpan>` + `style_text_range` + Parley ranged styling + inline span editing) & Color Emoji (`Rgba8Unorm` emoji atlas in `atlas.rs` + `GLYPH_COLOR`); SVG Export (`export_svg`), Export Presets (`exports` + `export_presets`), SVG Import (`import_svg` via `roxmltree` + `svgtypes`, Finder/clipboard SVG) | M2b (effects, blend modes, flip exported/imported in SVG) + §12 U-M2-6 | **`+1 / -0` (`svgtypes 0.16.2`)** | Offscreen Metal pixel tests for multi-color/bold/italic spans + Apple Color Emoji; SVG export->import round-trip tests; `lockdiff.py` exact `+1/-0`, single `wgpu 30.0.2` |
| **M2d** | **v9** (`m2c-v8.kyan`) | **Design Systems (Variables & Variants):** Variable Collections, Modes (Light/Dark), Aliases, Bindings & Pass 5 resolution; Component Sets, Variants (variant switching + override preservation) & Component Properties (Boolean, Text, InstanceSwap) | M2a (multi-page mode overrides, `DocIndex`), M2b (`effects` bindings), M2c (rich text / clean pipeline) + §12 U-M2-7..U-M2-8 | `+0 / -0` (frozen!) | Mode-switch Light/Dark propagation across pages & nested instances; variant swap preserving overrides; InstanceSwap cycle rejection; 10k perf re-verified `<= 0.5 ms` |

**Why this phase order wins:**
- **M2a first** fixes R12 and multi-page *before* adding new node fields, new rendering passes, or design-system layers — so every later phase benefits from fast 10k normalize, active-page `Scene::build`, and `Page` storage (rulers, page mode overrides).
- **M2b before M2c** ensures SVG Export/Import in M2c immediately supports `effects`, `blend_mode`, and `flip_x`/`flip_y` without a second SVG rewrite!
- **M2d last** lets Variables bind to the final M2 property surface (including unified `effects` and `Page.mode_overrides`) and lets Component Sets/Variants build cleanly on the R12-indexed Pass 4 engine.

---

## 8. Concrete M2a Node Breakdown (Serial, Workspace Root, `<= 120 min` / Node)

Each node leaves all 4 gates green (`cargo test --workspace`, native `cargo test`, `nsh check`, `nsh test`), updates `docs/agent-api.md` for new commands/queries, and keeps both `Cargo.lock` files byte-identical to `7afe402`.

| Node | Scope | Verification |
|---|---|---|
| **M2a-A** `m2a-foundation-debt` | Capture `crates/kyanbasu-core/tests/fixtures/m1d-v5.kyan` **before any v6 change**. Fix the 4 M1d review edge cases (§2.3: `boolean_nodes` Hug Frame, nested detach overrides, Inspector/eligibleComponent instance support, no-op flow override & Fill group resize). Convert `Kyanbasu::import_image` / `load_image` to `pub async fn` with off-thread decode (§2.2). | 4 M1d regression tests; async image import test in `App.test.tsx`; 4 gates green; lockfiles untouched. |
| **M2a-B** `m2a-r12-index` | Implement derived `DocIndex` (`source_to_copies`, `component_to_instances`, `layout_frames`, `groups`, `has_paths`) + dirty-set `Document::normalize_checked(dirty, measure)` + guarded `originals` capture (§2.1). Add `debug_assert!` parity check against full sync on random proptest edits. | Release `components_10k` normalize median `<= 0.5 ms`; undo/component proptests green; 4 gates green. |
| **M2a-C** `m2a-multipage-core` | Schema `CURRENT_VERSION = 6`, `Page` struct, `Document.pages`, `v5_to_v6` migration (`m0-v1`..`m1d-v5` fixtures), `create_page` / `delete_page` (with U7 `guard_delete`) / `rename_page` / `reorder_page` / `set_page_background` / `set_active_page`, cross-page `MoveNodes` & `Instance` sync, `Entry` page snapshots + `hint_page` undo auto-switch, active-page `Scene::build`, per-page `PageView` + `agent_page` isolation, updated `get_document` / `query_nodes` / `node` MCP schemas. | Core engine + agent e2e tests for multi-page CRUD, cross-page components, U7 page-delete guard, undo across page switches, viewer page-switch during agent work; 4 gates green. |
| **M2a-D** `m2a-multipage-ui` | Pages strip/section in `Layers` sidebar (add, switch, rename, delete with error toast on U7 guard, reorder), page badge in `Components` list, cross-page `Go to Main`, `nsh` bridge `pages` + `activePage` signals (`bridge.rs`), `View` / `Page` menu items, all edit actions gated on `canEdit()`. | `App.test.tsx` multi-page UI + viewer-read-only tests; 4 gates green. |
| **M2a-E** `m2a-clipboard-drop` | Add `"access": { "clipboard": true }` to `nsh.json`; implement `Session::serialize_clipboard` + `Command::PasteNodes` (with cross-doc image embedding & auto-detach for missing mains) + Cut/Copy/Paste Edit menu & shortcuts (preserving `<InlineSink>` & Inspector input copy/paste!); paste image from clipboard + Finder `onFileDrop` routing through async `import_image`. | Core clipboard round-trip & cross-doc instance detach tests; `App.test.tsx` copy/paste/drop tests; 4 gates green. |
| **M2a-F** `m2a-context-menu` | Right-click `InputEvent::ContextMenu` hit-select behavior + Canvas context menu (native or anchored popover per Architect #2 probe) covering Cut/Copy/Paste/Duplicate/Delete/Z-order/Group/Component actions, all gated on `canEdit()`. Update `docs/agent-api.md` & `docs/architecture.md` M2a section. | Core right-click selection tests; `App.test.tsx` context menu + viewer-disabled tests; 4 gates green. |
| **M2a-G** `m2a-live-verify` | Live desktop verification (`apple-ship dev` + `cua-driver` + real MCP/CLI + ACP panel): multi-page switching, cross-page component edit, Cmd+C/V node & image paste, Finder file drop, right-click context menu, async large-image import, release 10k bench sign-off. | Live verification report under `docs/reviews/m2a-live-verify.md`; zero blocking defects. |

---

## 9. Top Risks & Mitigations

| # | Risk | Mitigation |
|---|---|---|
| **M2-R1** | `DocIndex` staleness across undo/redo, open, or complex batch mutations | Recompute lazily on `Arc::make_mut` structural changes / restore; assert index == full-scan in `#[cfg(test)]` proptests. |
| **M2-R2** | Viewer switching pages while an agent is working breaks implicit-page agent writes | Separate rendered `active_page` from `agent_page` (initialized at `acquire`), plus explicit `page?: PageId` on root creation commands (§3.3). |
| **M2-R3** | `nsh 0.10.1` clipboard custom UTI / `onFileDrop` / native context menu quirks `[U]` | Bounded by Architect #2's live `nsh 0.10.1` probe; pre-decided fallbacks: JSON-sentinel plain text for clipboard, anchored TSX popover for context menu. |
| **M2-R4** | Negative-determinant `flip_x`/`flip_y` breaks `Affine::rotation_deg()` (`180°` bug `[V]`) or shader `fwidth`/clip AA | Explicit `decompose_rigid_flip()` in `geometry.rs` (§6.3); dedicated Metal pixel tests for flipped rotated rects, paths, clips, and text. |
| **M2-R5** | Blending 16 modes & inner shadows increases `T_scene` pool pressure | Reuse M1c's `384 MiB` pooled `T_scene` + `2048` step cap + `OutOfMemory` fallback (`[V architecture.md:665]`); cap `effects.len() <= 16`. |
| **M2-R6** | `svgtypes 0.16.2` under `nsh` host graph resolution `[U]` | Already verified `+1/-0` with zero third-party `DEPS-CHANGED` in both `Cargo.lock` and `ext/kyanbasu-native/Cargo.lock` `[V]`; re-run `nsh check && nsh test` in M2c stage 0. |
| **M2-R7** | Variable mode switch + component instance sync oscillation or override pollution | Strict single-direction pipeline (`Pass 4a -> Pass 5 -> Settle`), variables never write `overrides`, alias depth capped at 16, idempotence asserted by `Arc::ptr_eq`. |

---

## 12. USER DECISIONS NEEDED

Each decision lists concrete options, trade-offs, a recommended default, and the phase it blocks.

| # | Question | Options | Recommended Default | Blocks |
|---|---|---|---|---|
| **U-M2-1** | **Viewer page switching during agent control & camera persistence:** (a) Allow viewer to browse other pages while an agent works (isolating `agent_page` for implicit writes)? (b) Should per-page camera positions persist in `.kyan` files or stay session-only in memory? | (a) Viewer-browseable with `agent_page` isolation vs lock viewer to agent's page. (b) Session-only `page_views` vs persisted in `.kyan` (noisy git diffs on pan/zoom). | **(a) Viewer-browseable with `agent_page` isolation; (b) Session-only `page_views` (not persisted in `.kyan`).** Keeps git diffs clean and matches M0's "camera is not document state" invariant. | M2a |
| **U-M2-2** | **Undo behavior after switching pages:** If you edit Page 1, switch to Page 2, and press `Cmd+Z`, should Undo (a) undo the Page 1 edit and auto-switch back to Page 1 (Figma-like, single document undo stack), or (b) keep independent per-page undo stacks? | (a) Single document undo stack with auto-switch to `hint_page`; (b) Per-page undo stacks (breaks cross-page component/variable/move edits). | **(a) Single document undo stack with auto-switch to `hint_page`.** | M2a |
| **U-M2-3** | **Plain-text paste on canvas (`Cmd+V`):** When clipboard contains ordinary plain text (not Kyanbasu nodes, not `<svg>`, not an image) and the canvas is focused, should `Cmd+V` create a new `Text` node at viewport center, or ignore plain text? | (a) Create a `Text` node; (b) Ignore non-Kyanbasu/non-SVG/non-image plain text. | **(a) Create an `AutoWidth` `Text` node** at viewport center (matching Figma/Sketch). | M2a |
| **U-M2-4** | **Ruler guides persistence:** Should user-dragged ruler guides (horizontal/vertical guidelines on a page) be persisted in `.kyan` (`Page.guides`, undoable) or omitted in M2b (canvas rulers + smart guides + Frame layout grids only)? | (a) Persist `Page.guides` (undoable); (b) Canvas rulers + smart guides + Frame layout grids only (defer persistent ruler guides). | **(a) Persist `Page.guides`** (tiny additive field on `Page`, immediately useful with rulers). | M2b |
| **U-M2-5** | **Schema v7 `effects` unification:** Replace M1's `shadow`/`layer_blur`/`background_blur` on `NodeInit` with `effects: Vec<Effect>` (migrating v6 -> v7 cleanly, keeping `NodePatch` compatibility shims or updating `docs/agent-api.md`), vs keeping both old fields and a new `effects` array? | (a) Replace with canonical `effects: Vec<Effect>` in v7 (cleanest for Inspector, overrides, SVG, Variables); (b) Keep legacy fields alongside `effects` (dual-truth hazard). | **(a) Canonical `effects: Vec<Effect>` in v7** (with clean `v6_to_v7` migration; agents read/write `effects`). | M2b |
| **U-M2-6** | **SVG Import crate choice & Export Preset formats:** (a) Approve pinning `svgtypes = "=0.16.2"` (`+1` crate in both lockfiles, `removed=0`, 0 third-party `DEPS-CHANGED`, single `wgpu 30.0.2` `[V]`) alongside already-locked `roxmltree = "=0.21.3"`, vs zero-added-crate `roxmltree`-only custom parser, vs `usvg` (`+9` crates, drops `<text>` & flattens primitives)? (b) Export Preset formats: PNG + SVG only (0 extra crates), or also JPEG export (requires adding a JPEG encoder crate)? | (a) `roxmltree + svgtypes` (`+1` crate) vs `roxmltree`-only (`+0`) vs `usvg` (`+9`). (b) PNG + SVG vs PNG + SVG + JPEG. | **(a) `roxmltree = "=0.21.3"` + `svgtypes = "=0.16.2"` (`+1` crate); (b) PNG + SVG** (0 extra crates). | M2c |
| **U-M2-7** | **Deleting a Variable or Variable Collection in use:** Reject with `Validation { path: "variable" }` (strict like U7 component delete), or automatically detach bindings leaving each node's last resolved value intact (Figma-like)? | (a) Detach bindings leaving last resolved values (still undoable!); (b) Reject delete while any node binds to it. | **(a) Detach bindings leaving last resolved values** (reversible via Undo; far smoother UX for design tokens). | M2d |
| **U-M2-8** | **Component Set variant swap override matching:** When swapping an instance from Variant A to Variant B, preserve raw (non-property-bound) overrides by matching descendant `(name, kind, structural_index)`, or preserve **only** explicit Component Property (`Boolean`/`Text`/`InstanceSwap`) values? | (a) Preserve both Component Properties AND name+kind-matched raw overrides; (b) Component Properties only. | **(a) Preserve both Component Properties and name+kind-matched raw overrides** (matches Figma designer expectations). | M2d |
