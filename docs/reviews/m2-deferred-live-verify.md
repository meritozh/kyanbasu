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
- [ ] Exercise page navigation, page views, cross-page components and deletion protection.
- [ ] Check clipboard round trips within and across documents, plain text, pasted images and Finder drops.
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
