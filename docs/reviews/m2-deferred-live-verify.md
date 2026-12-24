# M2 deferred live GUI verification ledger

Status: M2a (`19c70cd`), M2b (`5a9932d`), M2c (`1dfca23`) and M2d (`01a73f5`) headless QA complete on `main`; live AppKit/Metal rows pending the combined post-M2 macOS verification and fix session. See [M2 architecture](../m2-architecture.md) and the [M1 ledger](m1-deferred-live-verify.md).

Keep rows unchecked until every subcheck passes on the real AppKit/Metal window. Record the tested commit, host, evidence, fixes and remaining limitations per phase. Headless and offscreen results are separate evidence.
Live results for M2a and M2b on 2026-12-24 are [recorded separately](m2-live-verify-ab.md). Unchecked rows still require live evidence.


## M2a — Foundation, pages and desktop editing, schema v6

Headless baseline (`93e6c94..19c70cd`, `nsh 0.10.1`, `rustc 1.100.1`, lockfiles byte-identical to `7afe402`): `cargo test --workspace --locked` 199 `#[test]` cases + `kyanbasu-acp` `client` process (38 `kyanbasu-render` tests including 37 offscreen Metal pixel tests, 18-tool MCP `agent_e2e`), native `cargo test --locked` 4/4, `nsh check` clean, `nsh test` 40/40 TSX (`App.test.tsx` 38, `tests/ImeProbe.test.tsx` 2), and `--release` `components_10k` `normalize` median `55.083 µs` (`Scene::build` `1.70025 ms`). `apple-ship dev` and `cua-driver` were not run during M2a; all live AppKit/Metal rows below remain pending.

### M2a-7 desktop acceptance
- [x] On a disposable copy of `m1d-v5.kyan`, open through File, Save As, inspect schema v9 (current writer) and reopen. Verify the original fixture is unchanged.
- [ ] Drag PNG and JPEG files from Finder with both sidebars visible, agent panel open and closed, at 1× and Retina scale with pan and zoom. Check highlight entry/leave, cursor alignment, +24/+24 world-point spacing, one Undo/Redo and mixed invalid drops. **Partial.** Both panel states and stagger verified at 2×. Neither attached screen runs at 1×. Hover transitions remain open.
- [ ] Use Finder Cmd+C on a distinctive photo and paste with Cmd+V. Compare dimensions and pixels to the source to rule out the Finder TIFF icon. Repeat with Paste Here. Copy a PDF and a folder separately and verify neither an icon nor filename appears. **Partial.** 224×128 PNG, Paste Here and PDF/folder rejection verified. A photographic JPEG clipboard comparison remains open.
- [ ] Right-click a selected member, another node and background near each window edge. Check Menu.popup placement and clamping, selection, Paste Here, all four Arrange bracket shortcuts and sibling boundaries. **Partial.** All four spec shortcuts and corner menus exercised. Selection preservation for a member of a multi-selection remains open.
- [ ] With external MCP/CLI and ACP control, check disabled mutations and drops, context Copy, same-page Go to Main, Stop and restored editing. **Partial.** MCP drop refusal and ACP navigation verified. ACP drop refusal was not independently sampled.
- [ ] Switch between InlineSink, Inspector and canvas while Edit is open and via shortcuts. Check native text edits stay isolated and canvas actions return on blur. **Partial.** Inline Edit menu and field shortcuts exercised. Open-menu transitions remain open.
- [ ] Decode a 20+ MiB supported image on import, fill replacement and drop. Pan and interact during decode, check responsiveness and repeat with page changes and Stop. **Partial.** All three routes exercised. Exact overlap with Stop was not established.
- [x] Record final release components_10k timing alongside the live build and host.

### M1 regression checks
- [ ] Open the v5 fixture, zoom into blurred layers and shadows, check viewport edges at both display scales, then save and reopen. **Partial.** Retina open/save and effects inspected. Dual-scale viewport sweep unavailable.
- [ ] Inspect instance radius and layout, promote a standalone instance, detach a nested instance and verify overrides after undo and redo. **Partial.** Promotion and detach exercised. Nested override replay across detach undo/redo remains open.
- [ ] Resize a Fill group, edit Hug text, arrange flow children and run a boolean with a Hug frame. Check geometry and overrides. **Partial.** Fill resize, AutoWidth typing, flow reorder and Hug union verified. Hug text override geometry remains open.
- [ ] Refocus point editing after cancellation. Press Cmd+A during inline selection changes and verify the full selection persists. **Partial.** Point refocus and repeated Select All passed. Same-frame pending selection timing was not isolated.

### Images, pages and editing
- [ ] Import and replace large images during Stop, Save and page changes. Check canvas responsiveness, no stale selection or fill after control returns, and no orphan images after reopening the saved file. **Partial.** Two fills shared one stored image after reopen. Stop timing remains open.
- [ ] Collapse and expand Pages, add a page, double-click its name, check focus, Escape, Return and blur. Reorder and duplicate, edit Background, verify page badges and the blocked deletion message. Check the cross-page Go to Main tooltip during agent control and same-page navigation. **Partial.** Page CRUD and blocked deletion exercised. Cross-page tooltip under control remains open.
- [ ] Switch pages at unchanged revision. Check background, layers, per-page camera, selection and expansion, idle text commit, IME and gesture refusal. Confirm viewer switching is blocked during agent control. **Partial.** Background, layers, camera, idle text commit and viewer lock observed. IME, expansion and gesture refusal remain open.
- [ ] Edit a main on another page, verify live copies, duplicate internal and external links, try deleting a referenced main page, then detach and delete. Check nearest survivor and global undo/redo navigation. **Partial.** Detach, delete and global history verified. Duplicate link remapping remains open.
- [ ] Copy a selection with an image and an overridden instance. Verify repeated Cmd+V offsets, cross-page centering, cross-document detach, paired main links with a rotated instance preceding its main, nested overrides under a detached outer instance, undo/redo and failed Cut safety. Paste an outer main and its instance without the inner main in both stacking orders across documents, and copy a nested instance directly (and inside a wrapper frame) from an outer instance to verify both outer-main and outer-instance overrides survive while unoverridden main edits propagate. **Partial.** Both stacking orders and nested propagation verified. Failed Cut preserved nodes. Prior clipboard contents after failure were not compared.
- [ ] Verify native Cmd+X/C/V in inline text, Inspector, page rename and agent input, then canvas shortcuts on blur. Check plain text creates AutoWidth text. **Partial.** AutoWidth and field edits verified. Complete shortcut matrix across all four fields remains open.
- [ ] Copy PNG/JPEG files in Finder and verify the actual pictures paste instead of TIFF icons. Check image-only clipboard data and Finder drops. **Partial.** PNG clipboard and PNG/JPEG drops verified. Image-only clipboard and JPEG copy remain open.
- [ ] Check focus-sensitive Edit actions, context menus, stacking order, undo and exclusive agent control. **Partial.** Context and stacking checked. Full focus matrix remains open.

## M2b — Precision tools and visual effects, schema v7

Headless baseline (`a7e8750..5a9932d`, `nsh 0.10.1`, `rustc 1.100.1`, `lockdiff.py` `+0/-0` wiring `kyanbasu-core` to locked `taffy = "=0.16.1"` in `c13594e`): `cargo test --workspace --locked` 229 `#[test]` cases + `kyanbasu-acp` `client` process (48 `kyanbasu-render` tests including 47 offscreen Metal pixel tests with 0 skips, 19-tool MCP `agent_e2e`), native `cargo test --locked` 4/4, `nsh check` clean, `nsh test` 45/45 TSX (`App.test.tsx` 43, `tests/ImeProbe.test.tsx` 2) + 4 native, and `--release` `components_10k` `normalize` median `47.916 µs` (`Scene::build` `1.241542 ms`, `Session::dispatch` `3.303917 ms`). `apple-ship dev` and `cua-driver` were not run during M2b; all live AppKit/Metal rows below remain pending.

- [ ] Open a copy of `m2a-v6.kyan` through File → Open. Save and reopen as v9 (current writer). Check Taffy parity against the v6 reference as you resize the Auto Layout main and check rotated bounds, wrapping, absolute placement and the overridden instance on Page 2. Verify undo and redo. **Partial.** v9 reopen, resize, undo/redo and overrides observed. Wrap and absolute probes used a separate frame. Full v6 reference comparison remains open.
- [ ] Exercise Shift+H/V, Arrange and Inspector on rotated nested selections. Check cursor direction, opposite resize anchor, mirrored text and local shadows, clipboard, undo and agent control. Confirm focused text fields receive uppercase letters. **Partial.** Reflections, resize, shortcuts, text focus and paste exercised. Rotated nested cursor directions remain open.
- [ ] Drag a constrained frame through the minimum and back, toggling Cmd mid-drag. Repeat on an instance (and on a duplicated instance) with the pointer stationary during Cmd toggles, inspect and override Constraints on a direct child inside an instance, stretch it via its parent, edit the main’s constrained path and reopen the file. Check nested children, Auto Layout flow explanation, Absolute positioning and one-step undo. **Partial.** Minimum, instance overrides and duplicate reopen verified. Driver holds modifiers throughout a drag. Path edit remains open.
- [ ] Add, reorder, hide and delete multiple shadows in the Inspector. Check scroll access, focus, undo and agent lockout. Compare Pass Through and Normal over an overlapping background, then flip a clipped frame containing text and transparent images. Check reflected outlines at Retina scale. **Partial.** Shadow editing, isolation and reflected clipping verified. Effect-specific lockout was not sampled.
- [x] On live Metal, compare stacked inner and drop shadows, blur and all blend modes over translucent content. Check crisp shadows on stroke-only paths and outside-stroked images, plus inset edges at 50% node opacity. Check clipping, zoom and overlay-free PNG export.
- [ ] Drag and resize near sibling edges at multiple zooms. Check Smart Guides, equal-spacing pills, attachment and release. Hold Cmd after pressing, release to resume snapping and confirm Auto Layout flow reordering wins. **Partial.** Spacing, snap release, flow reorder and held Cmd checked. Driver cannot change modifiers within a drag.
- [x] Press Shift+R. Check the 20pt rulers and labels during pan, zoom and Zoom to Fit. Drag guides out from both strips, move them, hide Rulers or disable Snap to Geometry to confirm hidden/disabled guides stop snapping, switch pages and reopen the file to check persistence. Drag back onto a ruler to delete and undo once.
- [x] Add Uniform, Columns and Rows on a rotated rounded Frame. Edit alignment, spacing, visibility and color, toggle Ctrl+G, test Snap to Grids, zoom out and check clipping and density. Delete and undo.
- [x] During an external MCP agent turn, call `query_snap` and check the viewer can toggle rulers and layout grids without changing document revision. Confirm guide drags and Inspector edits are blocked until Stop or release.

## M2c — Rich text, SVG and exports, schema v8

Headless baseline (`94e0a94..1dfca23`, `nsh 0.10.1`, `rustc 1.100.1`, `lockdiff.py` `+1/-0` adding `svgtypes = "=0.16.2"` alongside locked `roxmltree = "=0.21.3"` and `unicode-segmentation = "=1.14.0"` in `fe30f75`, root `Cargo.lock` `421 -> 422`, native `Cargo.lock` `396 -> 397`, single `wgpu 30.0.2`): `cargo test --workspace --locked` 247 `#[test]` cases + `kyanbasu-acp` `client` process (51 `kyanbasu-render` tests including 49 offscreen Metal pixel tests with 0 skips + 2 unit tests, 23-tool MCP `agent_e2e`), native `cargo test --locked` 4/4, `nsh check` clean, `nsh test` 48/48 TSX (`App.test.tsx` 46, `tests/ImeProbe.test.tsx` 2) + 4 native, and `--release` `components_10k` `normalize` median `64.625 µs` (`Scene::build` `1.90425 ms`, `Session::dispatch` `4.714459 ms`). `apple-ship dev` and `cua-driver` were not run during M2c; all live AppKit/Metal rows below remain pending (use disposable files).

- [ ] With inline editing active, click and drag on the same rotated text node, double-click a word, then triple-click a wrapped line. Check the native selection and caret after moving across 👨‍👩‍👧‍👦 and combining accents.
- [ ] Compose CJK text across a styled range, commit and undo once. Verify pending formatting, cancellation, and controller handoff in the native text sink.
- [ ] Select a range across Latin, CJK and 🎨🚀👨‍👩‍👧‍👦. Check mixed typography, Inspector field focus and Cmd+A, Cmd+B/I/U toggling once, marked-text blocking and viewer disablement in AppKit.
- [ ] Render a known COLRv0 font with translucent layers on light and dark backgrounds. Compare antialiased edges with the exported SVG emoji and check for dark fringes.
- [ ] Check flipped and rotated underline/strikethrough, emoji edges and drop/inner shadows on Retina and external displays, including ruler labels and image fills.
- [ ] Import the same SVG through Insert, Finder drop and clipboard paste. Check placement, editable groups, clips and spans, one-step undo, and viewer disablement during agent work.
- [ ] Compare semantic and outlined SVG exports in a macOS viewer. Inspect asymmetric corners, inside/outside strokes, gradients, reflected shadows, image crops, line breaks and emoji. Verify export presets on the desktop.
- [ ] On Metal, inspect Apple Color Emoji at 1× and 2×. Move and delete across a ZWJ family during IME use. Check transparent edges and drop and inner shadows.
- [ ] Use Insert → SVG…, drop mixed SVG/PNG/JPEG files from Finder and paste raw `<svg>` over a clipboard image. Check stagger, selection, one undo and picker cancellation.
- [ ] Save the page through File → Export SVG…. In Inspector → Export, edit scale, suffix and Outline text, remove and undo. Choose a folder via Export… and check PNG sizes, SVG viewBox and collision rejection. Repeat both exports while an agent controls the document.
- [ ] Open a copy of `m2b-v7.kyan`, save as v8 and reopen. Compare pages, effects, flips, guides and grids and verify empty initial spans and presets.
- [ ] From external MCP, acquire control and exercise `import_svg`, `export_svg` and `export_batch`. From the ACP panel verify both path operations and every batch export return `user_only` without filesystem changes.

## M2d — Variables and component sets, schema v9

Headless baseline (`480712c..01a73f5`, `nsh 0.10.1`, `rustc 1.100.1`, `lockdiff.py` `+0/-0` with root `Cargo.lock` `422` and native `Cargo.lock` `397` byte-identical to `fe30f75`, single `wgpu 30.0.2`, `nsh.json` untouched): `cargo test --workspace --locked` 259 `#[test]` cases + `kyanbasu-acp` `client` process (51 `kyanbasu-render` tests including 49 offscreen Metal pixel tests with 0 skips + 2 unit tests, 25-tool MCP `agent_e2e`, all 8 fixtures `m0-v1.kyan`..`m2c-v8.kyan` migrating to v9), native `cargo test --locked` 4/4, `nsh check` clean, `nsh test` 52/52 TSX (`App.test.tsx` 50, `tests/ImeProbe.test.tsx` 2) + 4 native, and `--release` `components_10k` `normalize` median `59.708 µs` (`Scene::build` `1.215292 ms`, `Session::dispatch` `3.304291 ms`, `rebuild_10k` `1.000417 ms`). `apple-ship dev` and `cua-driver` were not run during M2d; all live AppKit/Metal rows below remain pending (use disposable files).

### Variables and modes (§8.1)

- [ ] Open Variables from the toolbar. Create and rename collections, add Light and Dark, change the default, rename and remove an unused mode. Verify removal of an in-use mode is rejected until its overrides are cleared.
- [ ] Create Color, Number, String and Boolean variables. Edit literals and aliases in both modes. Reject an alias cycle and a rich-text content binding without changing the canvas.
- [ ] Bind solid fill, stroke and shadow colors, individual radii, opacity, gap, each padding edge, font size, text content and visibility. Verify each Variable bindings picker label, choose Unbound on one field and directly edit another. Confirm unrelated bindings survive.
- [ ] With nothing selected, switch Light/Dark on two pages independently. Override a nested Frame and a cross-page Instance. Switch variants and check nearest mode, text reflow and layout. Return each selector to Auto (inherited) and verify fallback to the collection default.
- [ ] Delete an in-use variable and then a collection. Check last resolved values in each subtree, undo and redo each deletion, then save and reopen with links restored.

### Component sets and properties (§8.2)

- [ ] Select two unlocked mains named State=On and State=Off. Try Combine as Variants via Insert and Inspector. Check locked selection, distinct expandable Layers icons, and default-variant insertion from Components.
- [ ] Edit axis names and values, add another axis and assign distinct tuples on the child mains. Change the default and insert again. Verify invalid duplicates are rejected atomically.
- [ ] Copy a swapped slot with children, detach its outer instance, and verify slot rotation, opacity and mode remain intact. Paste an instance into a different document and check its exposed text and visibility survive as ordinary values.
- [ ] Expose Boolean, Text and InstanceSwap on a set and a standalone main. Bind descendant visibility, text and nested component, edit slot IDs, and exercise all instance controls and Reset Properties. Try editing an exposed field directly and check single-writer feedback. Reject a cyclic swap.
- [ ] Switch instance axes with overrides matched by PropId, slot ID and unique name/kind. Check an ambiguous or missing match drops only the unmapped override and displays its key in the warning status. Undo and redo the switch.
- [ ] Try deleting the set with a live instance on another page (U7). Expect rejection without edits. Detach the reference, delete, undo and inspect variant and property definitions.

### Files and control

- [ ] Open a disposable copy of `m2c-v8.kyan` via File → Open, Save As, verify schema v9 and reopen. Compare rich emoji spans, SVG clips, images, guides and cross-page instances. Verify the original fixture is unchanged.
- [ ] From external MCP, acquire control and inspect `get_variables` and `get_component_set`. Dispatch `set_mode_override`, `bind_variable`, `set_instance_property` and `set_instance_variant`. Check live updates and default drop warnings, then repeat with `on_unmapped: "reject"` and verify rollback.
- [ ] With external MCP and then ACP in control, verify every new mutating toolbar, menu, sidebar and Inspector control is disabled, including already-open choices and drafts. Check active-page Go to Main stays enabled and cross-page navigation is blocked. Press Stop, verify editing resumes and stale writes fail.
