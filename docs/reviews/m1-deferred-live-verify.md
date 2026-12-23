# M1 deferred live GUI verification ledger

Status: active ledger. Because the macOS host display is locked during headless milestone runs, live desktop GUI checks (`apple-ship dev`, `apple-ship deploy` + real AppKit window interaction via `cua-driver`) are deferred to a single combined live pass once M1d completes and the display is unlocked.

Rule (per [m1-architecture.md](../m1-architecture.md) §11 R14): never claim a simulated or headless test as a live GUI pass. Each phase completes its Rust, native, TSX, offscreen Metal, and MCP e2e gates headlessly first, appends its live-only checks here, and verifies them against the real running app window in the post-M1d live session.

---

## M1a — Rotation, analytic rounded clip, groups, marquee, arrange, schema v2

Headless baseline: **passed at `2e27a83`** (`../acp-universe` at `06f8428`; `cargo test --workspace` 86 passed, native `cargo test` 3 passed, `nsh check` clean, `nsh test` 12/12). Initial blocked smoke record: [m1a-smoke.md](m1a-smoke.md).

### Pointer creation, rotation, and rotated resize
- [ ] **Real pointer drawing:** Launch via `apple-ship dev` (or deployed `Kyanbasu.app`), select Frame (`F`), Rectangle (`R`), Ellipse (`O`), and Text (`T`), and create nodes on the live `gpuView` canvas with real pointer drags/clicks.
- [ ] **Inspector rotation edit:** Select a node, commit a finite angle in the Inspector `Rotation °` field, and verify the canvas selection outline and node render at the new clockwise angle.
- [ ] **Rotate handle zone & `Shift` 15° snap:** Hover 4–16 view px outside a corner of the oriented selection box (confirm `Cursor::Grab`, then `Cursor::Grabbing` during drag), drag to rotate smoothly around the box centre, hold `Shift` mid-drag to confirm 15° snapping (local angle for a single node, delta for a multi-selection), and release to confirm a single `"Rotate"` undo entry.
- [ ] **Rotated resize (single and multi-selection):** Drag resize handles on a rotated node (confirm opposite handle stays anchored in world space, and centre stays anchored with `Alt`), then resize a multi-selection / group containing rotated members (with and without `Shift` uniform lock).

### Marquee selection, groups, and arrange
- [ ] **Marquee pointer gestures:** With Select (`V`), drag on empty canvas to draw the `MARQUEE` overlay (1 px accent outline + 10% fill); verify rotated nodes whose AABB intersects the marquee but whose OBB misses are *not* selected; verify `Shift`-drag adds to the press-time selection; verify dragging `>= 2` pt on the body of an unselected root frame with children starts a marquee while clicking without dragging selects the frame and dragging a selected frame moves it; verify `Escape` cancels an active marquee and restores the prior selection; verify marquee commits produce no undo entry.
- [ ] **Group and ungroup (`Cmd+G` / `Shift+Cmd+G` / UI):** Group 2+ nodes (including rotated nodes) via `Cmd+G`, Inspector `Group`, and `Arrange -> Group` (verifying `crypto.randomUUID()` works in the live nsh runtime); verify group row expansion and icon in `Layers`; drag the selected group to confirm it moves rigidly as a unit (including any locked child inside the group); ungroup via `Shift+Cmd+G`, Inspector `Ungroup`, and `Arrange -> Ungroup` and verify world positions, composed rotation, multiplied opacity, and visibility survive unchanged.
- [ ] **Group hit promotion and double-click entry:** Click a child of an unselected nested group on the canvas to confirm outer-group promotion; double-click to enter one group level at a time (`outer -> inner -> leaf`); `Cmd+click` to select the deepest leaf directly.
- [ ] **Align and distribute:** Exercise all six align directions (`left`, `center`, `right`, `top`, `middle`, `bottom`, both 1-node align-to-parent and multi-node align-to-selection) and both distribute axes (`horizontal`, `vertical` with 3+ nodes) from the Inspector `Arrange` buttons, the `Arrange` menu (plus `Rotate 90° CW` / `Rotate 90° CCW`), and canvas keyboard shortcuts (`Alt+A/H/D/W/V/S`, `Alt+Shift+H/V`).
- [ ] **Native menu & shortcut focus isolation:** Confirm native macOS menu bar delivery for `Cmd+G`, `Shift+Cmd+G`, `Edit -> Select All`, and `Arrange` items; confirm `Cmd+A` selects siblings/roots when the canvas is focused, while `Cmd+A` (select all text) and `Alt`-letter input (e.g. `Alt+A` -> `å`) inside a focused Inspector `Field` go to the text field instead of triggering canvas shortcuts.
- [ ] **Per-step undo/redo:** Step `Cmd+Z` and `Shift+Cmd+Z` back and forward across pointer draw, rotate, rotated resize, group, child drag inside group, ungroup, align, and distribute.

### Visual rendering, export, file migration, and live exclusive control
- [ ] **Rotated rounded-frame clipping & shadow visual check:** Inspect a rotated frame with `clip_content: true` and large `corner_radius` clipping overflowing child shapes and rotated/unrotated text on the live Metal surface (smooth AA at rounded corners, rotated local shadow offset matching the node's orientation, crisp pixel-snapped unrotated text and outlines).
- [ ] **PNG export visual check:** Run `Kyanbasu --cli snapshot` (viewport) and `export_png` (`Region::Node` on a rotated node/card) against the live session and visually compare the exported PNGs with the on-screen canvas.
- [ ] **M0 v1 `.kyan` copy open & save migration via UI:** Copy `crates/kyanbasu-core/tests/fixtures/m0-v1.kyan` to a scratch path (leaving the committed fixture untouched), open the copy through `File -> Open…` (`Cmd+O`), verify the scene renders cleanly and starts clean (not dirty), save through `File -> Save` (`Cmd+S`), and verify the scratch file upgrades to `"version": 2` and reopens identically.
- [ ] **Live external MCP / `--cli` exclusive control, read-only UI, and Stop:** Connect an external MCP client (or script socket session), call `begin_work`, and verify on the live window that the toolbar control strip appears (`<agent> is working` + `Stop`), toolbar tools, `Undo`/`Redo`, Inspector `Rotation °` and `Arrange` buttons, and `Arrange` / `Edit -> Select All` menu items disable (`!canEdit()`), while canvas hover, click-select (`Shift`-toggle), `Layers` expand/select, `File -> Save`, and wheel/pinch navigation remain usable (and canvas pointer drag does *not* start a marquee, move, resize, or rotate). Open an agent gesture, click **Stop** in the live UI, and verify control immediately returns to the user, the unfinished agent gesture rolls back, committed agent edits remain undoable, and subsequent writes from that agent return `stopped_by_user` until re-authorized.

---

## M1b — Vector paths, pen tool, point editing, dashes/caps/joins, booleans, inline text + IME, schema v3

Headless baseline: **passed at `fe73904`** (`2e27a83..fe73904`; `../acp-universe` at `06f8428` 44/44; `cargo test --workspace` 114 passed + `client` binary, 22/22 offscreen Metal pixel tests, native `cargo test` 3 passed, `nsh check` clean, `nsh test` 18/18, `lockdiff.py` strictly within §12 U3 and frozen at `6c5f184`).

### Vector paths, pen tool, point editing, booleans, and strokes
- [ ] **Pen tool (`P` / Toolbar) and per-point undo:** Select Pen via `P` and the Toolbar button on the live canvas; verify corner clicks, symmetric cubic handle drags, `Alt` symmetry breaks, live flattened curve previews, first-anchor proximity closure, `Enter`/`Escape` completion, per-anchor `Cmd+Z` / `Shift+Cmd+Z` undo/redo, and mid-draft agent `begin_work` takeover.
- [ ] **On-canvas path point editing:** Double-click a selected rotated path to enter point editing; drag anchors and handle knobs, press `Escape` mid-drag to verify rollback, select an anchor and press `Delete`/`Backspace` to remove it, and click outside to exit.
- [ ] **Flatten, destructive booleans, and stroke/path UI controls:** Flatten rotated rounded rectangles and ellipses, edit anchors/handles, and exercise `Union`, `Subtract` (crescent order and style inheritance from bottom operand), `Intersect`, and `Exclude` across parents from both Inspector `Path` and the `Arrange` menu; verify stacking, undo/redo, locked-operand rejection, `Nonzero`/`Evenodd` fill rule, radial gradient fills, dash pattern/offset, caps (`Butt`, `Round cap`, `Square` closing gaps `<= width`), joins (`Miter`, `Round join`, `Bevel`), miter limit, `Layers` path icon, and `!canEdit()` disabling during agent control.
- [ ] **Path hit-testing and resize:** Verify click-through inside `evenodd` holes, zoom-dependent stroke hit tolerance (`width/2 + 3/zoom`) on open and unfilled paths, and single- and multi-selection path resize on the live canvas.

### Conditional 4× MSAA rendering, PNG parity, and schema v3 UI migration
- [ ] **Live Metal 4× MSAA vs 1× transition and PNG export parity:** Compare the live Metal canvas against `--cli snapshot` / `export_png` at 1× and 2× while resizing the window, zooming, and toggling visibility of the last path (switching between 4× MSAA resolve and 1× direct rendering); check glyph sharpness, selection/pen/text overlays, painter interleaving of SDF shapes and paths, rotated rounded-frame clips, linear/radial gradient fills, holes, and dashed caps/joins.
- [ ] **M1a v2 `.kyan` copy open & save migration via UI:** Copy `crates/kyanbasu-core/tests/fixtures/m1a-v2.kyan` to a scratch path (leaving the committed fixture untouched), open it via `File -> Open…`, verify rotated group and rounded-clip geometry render cleanly without marking the file dirty, save via `File -> Save As…`, verify `"version": 3` in the saved JSON, and reopen identically.

### Inline on-canvas text editing, macOS AppKit IME, and live exclusive control
- [ ] **Inline text creation, rotated editing, and Inspector guard:** Click with Text (`T`) to create and type inline (and verify cancelling/finishing empty deletes the provisional node), then double-click existing rotated text; verify Latin and CJK insertion, native arrow navigation, `Shift`-arrow selection, `Cmd+A`, deletion, transformed blue caret, selection highlight, and marked-text underline; verify Inspector `Content` stays read-only while inline editing is active; click outside to confirm a single `"Edit text"` undo entry and press `Escape` on a subsequent edit to confirm rollback to base.
- [ ] **macOS AppKit IME candidate window, index-0 preedit, and node switching (`fe73904`):** With the transparent `<InlineSink>` focused above `<Canvas>`, compose Japanese and Chinese text (including at index 0 of existing text, verifying marked UTF-16 selection offsets keep the insertion point at index 0 through commit) and verify the macOS candidate window tracks the transformed caret under zoom and rotation; switch directly from one text node to another while editing and verify typing and `Escape` target the new node despite any late blur; confirm blur, `Escape`, and `Stop` discard uncommitted marked text, `<Canvas>` single-key shortcuts (`P`, `V`, etc.) resume after sink blur/unmount, and viewer double-click during agent control never mounts the sink.
- [ ] **Live agent takeover and `Stop` during IME composition:** Attempt external MCP `begin_work` during active user IME composition and confirm `busy` (`gesture_label: "Edit text"`) with the live candidate intact; commit the candidate, retry `begin_work`, and confirm auto-commit + sink unmount; run an agent inline text edit with active composition, click **Stop** in the live UI, and verify rollback to the pre-edit base, immediate control return to User, and zero late native text insertion.

---

## M1c — Effects (layer blur, background blur, text/path shadows, isolated opacity), images, schema v4

Deferred until the combined live pass after M1d (display locked).

- [ ] Open scratch copies of v1, v2 and v3 fixtures, save as the current version and reopen. Check the v3 ring hole, dashes, radial fill, rotations and rounded clip.
- [ ] With the running app, import a local file via `--cli call import_image`, inspect the rectangle and undo it. Check that the panel accepts inline data and rejects a local path.
- [ ] Insert PNG and JPEG files, exercise all image modes, undo/redo and reopen after moving the originals. Verify unsupported files leave the canvas unchanged.
- [ ] Check Effects controls, text/path/image shadows, layer and background blur, isolated overlapping children in translucent frames and groups, and node export edges.
- [ ] Check disabled editing during agent control and restored access after Stop.

---

## M1d — Auto layout, components, schema v5

_Pending M1d headless implementation and QA; live checks will be populated by the M1d docs node prior to the combined live verification pass._

## M1c — Compositing and export (deferred until after M1d)

- [ ] On the live Metal canvas, scrub layer and background blur while panning and zooming. Inspect rounded rotated masks, path holes, text, and clipped descendants. Verify sharp selection handles, caret and pen overlays throughout.
- [ ] Adjust opacity on frames and groups with overlapping opaque children. Check that overlaps stay uniform, including after undo/redo.
- [ ] Rotate shadowed text and paths, change spread and offset, then compare the exported node PNG with the canvas for complete blur and shadow tails.

## M1c — Image rendering (deferred until after M1d)

- [ ] Import PNG and JPEG photos. Compare fill, fit, transformed crop and tile on the live canvas at different zoom levels and display densities. Check tile seams and minification while panning.
- [ ] Compare canvas and PNG export for a rotated rounded photo with stroke and shadow, an image-filled path clipped by a rotated frame, and stacked fills with blur and isolated opacity. Save, reopen and compare again.

## M1c — Desktop controls and persistence (deferred until after M1d)

- [ ] Choose Insert → Image… and check the native panel filters PNG, JPG and JPEG. Cancel without changing history, then insert both formats and inspect selection and intrinsic size.
- [ ] Switch a solid fill to Image. Try Fill, Fit, Crop and Tile on a non-square photo, adjust image opacity, replace the photo and undo/redo. Check that placement, other fills and scale mode survive replacement.
- [ ] Add Layer Blur and Background Blur over colorful shapes. Toggle visibility, edit radius at 0 and 256, remove and undo. Verify zero backdrop leakage outside a rotated rounded mask. Groups should offer only Layer Blur under Effects.
- [ ] Toggle shadows on Text and Path in the Inspector and inspect offsets live. At 50% Group and Frame opacity, verify that overlapping children composite uniformly.
- [ ] Open a disposable copy of m1b-v3.kyan via File → Open, save as a new file, verify v4 and reopen. Save a document with repeated images, move the source files away and reopen to verify embedded content.
- [ ] Connect an external MCP client, acquire control and run import_image. Verify the new image appears while Insert → Image… and all Inspector edits are disabled. Press Stop, confirm further client mutations are denied and edit the image locally.
