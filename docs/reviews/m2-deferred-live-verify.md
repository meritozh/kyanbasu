# M2 deferred live GUI verification ledger

Status: pending the combined post-M2d macOS session. See [M2 architecture](../m2-architecture.md) and the [M1 ledger](m1-deferred-live-verify.md).

Keep rows unchecked until every subcheck passes on the real AppKit/Metal window. Record the tested commit, host, evidence, fixes and remaining limitations per phase. Headless and offscreen results are separate evidence.

## M2a — Foundation, pages and desktop editing, schema v6

Headless baseline and final checklist pending completion by `m2a-drop-context-zorder`.

### M1 regression checks
- [ ] Open the v5 fixture, zoom into blurred layers and shadows, check viewport edges at both display scales, then save and reopen.
- [ ] Inspect instance radius and layout, promote a standalone instance, detach a nested instance and verify overrides after undo and redo.
- [ ] Resize a Fill group, edit Hug text, arrange flow children and run a boolean with a Hug frame. Check geometry and overrides.
- [ ] Refocus point editing after cancellation. Press Cmd+A during inline selection changes and verify the full selection persists.

### Images, pages and editing
- [ ] Import and replace large images during Stop, Save and page changes. Check canvas responsiveness, no stale selection or fill after control returns, and no orphan images after reopening the saved file.
- [ ] Collapse and expand Pages, add a page, double-click its name, check focus, Escape, Return and blur. Reorder and duplicate, edit Background, verify page badges and the blocked deletion message. Check the cross-page Go to Main tooltip during agent control and same-page navigation.
- [ ] Switch pages at unchanged revision. Check background, layers, per-page camera, selection and expansion, idle text commit, IME and gesture refusal. Confirm viewer switching is blocked during agent control.
- [ ] Edit a main on another page, verify live copies, duplicate internal and external links, try deleting a referenced main page, then detach and delete. Check nearest survivor and global undo/redo navigation.
- [ ] Copy a selection with an image and an overridden instance. Verify repeated Cmd+V offsets, cross-page centering, cross-document detach, paired main links, undo/redo and failed Cut safety.
- [ ] Verify native Cmd+X/C/V in inline text, Inspector, page rename and agent input, then canvas shortcuts on blur. Check plain text creates AutoWidth text.
- [ ] Copy PNG/JPEG files in Finder and verify the actual pictures paste instead of TIFF icons. Check image-only clipboard data and Finder drops.
- [ ] Check focus-sensitive Edit actions, context menus, stacking order, undo and exclusive agent control.

## M2b — Precision tools and visual effects, schema v7

Headless baseline pending.
- [ ] Verify guides, snapping, rulers, grids, effects, blend modes, flips and constraints with live gestures.

## M2c — Rich text, SVG and exports, schema v8

Headless baseline pending.
- [ ] Verify rich text, IME, emoji, SVG exchange and export presets on the desktop.

## M2d — Variables and component sets, schema v9

Headless baseline pending.
- [ ] Verify variable bindings and modes, component properties and variants, then repeat cross-phase open/save and agent-control checks.
