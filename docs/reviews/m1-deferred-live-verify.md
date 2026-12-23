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

- [ ] After M1d, open the v2 fixture in the desktop app, save as v3, reopen and check rotated group and clip geometry. Verify path selection through holes, zoom-dependent stroke tolerance, and single and multi-selection resize on canvas.

- [ ] After M1d, flatten rotated rounded rectangles and ellipses, edit path anchors and handles, then exercise all four booleans across parents. Check crescent order, style, stacking, undo/redo, locked operands and disabled controls during agent ownership.

- [ ] After M1d, compare the live canvas and PNG at 1× and 2× while resizing, zooming and toggling the last visible path. Check glyph sharpness, selection overlays, overlapping SDF shapes, rotated rounded clips, gradient fills, holes and dashed caps/joins. Round and square caps can close gaps no wider than the stroke.

- [ ] After M1d, use P and the toolbar Pen on the live canvas. Verify corner clicks, symmetric drags, Alt breaks, curved previews, first-anchor closure, Enter/Escape, per-point undo and agent takeover mid-draft. Double-click a selected rotated path, drag anchors and knobs, cancel, delete a point and exit by clicking outside. Check dash fields, caps, joins, miter limit, fill rule, Layers icon and all Arrange path actions in user and viewer modes.

- [ ] Compose at the start of existing text and confirm the candidate stays at the insertion point through commit. Switch directly to another text node and verify typing and Escape target the new node despite any late blur.
- [ ] After M1d on macOS, focus the transparent sink over Canvas, choose Japanese and Chinese candidates, verify the candidate window follows the transformed caret under zoom and rotation, and check blur, Escape and Stop discard marked text. Confirm Canvas shortcuts resume after blur/unmount and viewer double-click never mounts the sink.

- [ ] Use a copy of `m1a-v2.kyan` via File → Open and Save As, inspect the v3 header and reopen it. Compare 4× MSAA edges over the live GPU surface. Visually check Inspector dash patterns, caps, joins and boolean results at multiple zooms.
- [ ] Create text with T, then double-click existing rotated text. Check Latin and CJK insertion, arrows, Shift-selection, deletion, caret, highlight and marked underline. Click outside for one Undo, Escape to revert and blur during preedit to retain only committed text. Verify Inspector Content is read-only during editing.
- [ ] Attempt live agent acquisition while composing and expect `busy` with the candidate intact. Retry after commit and confirm the sink disappears. Stop during an agent composition and verify rollback to the edit base, control return and no late native insertion.

---

## M1c — Effects (layer blur, background blur, text/path shadows, isolated opacity), images, schema v4

_Pending M1c headless implementation and QA; live checks will be populated by the M1c docs node._

---

## M1d — Auto layout, components, schema v5

_Pending M1d headless implementation and QA; live checks will be populated by the M1d docs node prior to the combined live verification pass._
