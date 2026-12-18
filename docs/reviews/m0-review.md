# Kyanbasu M0 review (b3bf8bc..9be75f5) — verdict: changes_requested

Evidence base: read all non-test sources in full against docs/architecture.md: core
session/history/command/document/model/tools/snapshot/geometry/file/text, render
lib/scene/stream/atlas/offscreen, agent lib/tools/client, native lib/canvas/bridge, TSX App/editor/menu/
Inspector/Layers/Toolbar. Controls.tsx was scanned for state; it holds only a field draft signal.
scene.wgsl, App.test.tsx and the test bodies were NOT read line by line; only test names and the asserts
cited below were. All four §3.1 gates pass: `cargo test --workspace` (core 10+8, render 9, agent 1+e2e 1),
native `cargo test` (3), `nsh check` (ok) and `nsh test` (7/7). Invariant 4 holds: nsh.json
`>=0.10, <0.11`; nsh-core/nsh-gpu `0.10.0`; one wgpu 30.0.2 in each lockfile; no `panic = "abort"`. The
`nsh-dev = "=0.10.0"` pin under `cfg(any())` (9be75f5) is a no-link resolver constraint. Key names from
nsh-core 0.10.0 `KeyEvent.key` use DOM spelling ("ArrowLeft", "Escape", " "), which matches core after
lowercasing. Behavioural claims B2/N1/N10 were run in a scratch crate: /tmp/kyan-probe/tests/probe.rs.

## Blocking

### B1. Every MCP tool error is rejected by the TS MCP SDK, hiding the typed error
- Basis: SDK and rmcp source reading. No TS client call was executed.
- Where: crates/kyanbasu-agent/src/tools.rs:171 (`CallToolResult::structured_error(json!(err))`),
  :179-180 (`failure` → `{"message":..}`), with output schemas at :213/:219/:225/:261/:275/:328/:335.
- rmcp 3.16 `structured_error` sets `structured_content: Some(value), is_error: Some(true)`
  (rmcp-3.16.0/src/model.rs:4456-4463).
- @modelcontextprotocol/sdk 1.26/1.29/1.30 `Client.callTool` (dist/esm/client/index.js ~L486-510)
  validates `structuredContent` against the tool's `outputSchema` whenever it is present, even when
  `isError` is true. `DispatchError {index, kind, message}` lacks DispatchOk's required
  `rev, seq, created_ids, changed_ids`; `{"message"}` lacks ImageInfo's fields.
- Failure: a TS-SDK MCP client (Claude Code and the like) calling `dispatch` that hits Busy,
  StaleRevision or a validation error gets
  `McpError(InvalidParams, "Structured content does not match the tool's output schema")`. The
  command index, `kind`, and `busy.gesture_label` are lost, so "agents retry on Busy" and
  "the error names the command index" (§1 Undo row, §2.1, §3.2 Dispatch) don't hold for those clients.
  The e2e test uses the rmcp client, which does not validate, so it passes.
- Fix (minimal): on error return `CallToolResult::error(vec![ContentBlock::text(json.to_string())])`
  with `structured_content: None` (the SDK skips validation then). The alternative is to declare
  `outputSchema` as a union (`DispatchOk | {error: DispatchError}`) and always return a schema-valid
  value. Add an e2e assertion that every result's `structured_content` (if any) validates against
  that tool's advertised `output_schema` (for example with the `jsonschema` crate), covering the
  failing batch, stale_revision, busy undo and export failure cases. Those asserts in
  crates/kyanbasu-agent/tests/e2e.rs:135-139,156-158,261-263 read error `structured_content` and must
  move to parsing the text content.

### B2. An agent's unfinished `simulate_input` drag locks the user out until the agent disconnects
- Where: crates/kyanbasu-core/src/session.rs:346-360 (Busy gate),
  crates/kyanbasu-core/src/tools.rs:63-69 (`allows_foreign_input`), :198-205 (`cancel` emits
  CancelGesture only if a drag exists).
- Repro (probe `agent_drag_blocks_user_escape_and_cancel`): agent
  `simulate_input [pointer_down on node]` → then Origin::Input Escape → Busy; Origin::Input
  PointerCancel (canvas on_blur) → Busy; Origin::Ui `cancel_gesture` → Busy; user pointer_down → Busy.
  Inspector edits and menu Undo are also Busy. Only `Connection::drop` (tools.rs:116-131) clears it,
  and stdio MCP clients keep the connection open for the whole session. An agent that errors or
  stops between `pointer_down` and `pointer_up` (a normal LLM failure) leaves the user unable to
  edit anything, with no way to recover in the UI short of quitting.
- Second route (probe `agent_begin_gesture_lockout_escape_is_noop`): agent `dispatch [begin_gesture]`
  then stalls. There is no drag, so the user's Escape passes the gate but `cancel()` emits nothing;
  it returns Ok and the gesture stays. Ui `delete_nodes` gets Busy. A stuck Ui "Opacity" scrub
  blocks canvas edits the same way.
- Fix: user preemption. In the Busy gate, let `Command::CancelGesture` through from `Origin::Ui`
  or `Origin::Input` for any gesture owner. Let `Input{Key escape down}` and `Input{PointerCancel}`
  from `Origin::Input` through. Change `cancel()` (crates/kyanbasu-core/src/tools.rs:198-205) to push
  CancelGesture whenever `state.gesture` is Some, not only when a drag exists. The agent's next
  `pointer_move` / `pointer_up` then finds no drag and degrades to hover or a no-op. Optionally add
  a lease (cancel a foreign gesture idle > N s). Add a core test mirroring the probe.

## Non-blocking (recommend before M1)
- N1 Lost PointerUp wedges canvas clicks: crates/kyanbasu-core/src/tools.rs:109 `require(drag.is_none(), "pointer_down")`.
  After a missed PointerUp (or a PointerUp whose lowered batch fails, e.g. a Draw into a frame at
  MAX_DEPTH), every new click is rejected ("invalid pointer_down") and agents get Busy, until the
  user presses Escape or the canvas blurs. Probe `lost_pointer_up_wedges_pointer_down` confirms this. Fix: on
  PointerDown with a same-origin stale drag, lower `cancel()` first, then press.
- N2 TSX read-modify-write lost update: Inspector.tsx:158 (`fills = n.fills.slice()`), :243/:287
  (stroke/shadow spread) build whole-value patches from the async `inspector` signal with
  `expected_rev: None` (bridge.rs:166). An agent edit to fills/stroke/shadow landing before the
  signal drain is silently reverted and recorded as a UI undo entry. Fix: let `Kyanbasu.dispatch`
  take an expected rev (or node rev precondition), or add element-level paint commands.
- N3 Agent `set_selection` (editor-only, always allowed) during an inspector opacity scrub remounts
  Properties (Inspector.tsx:348 key) → `cleanup(endScrub(true))` cancels the user's scrub. Further
  slider events then start a new "Opacity" gesture on the agent-chosen nodes.
- N4 Spec drift §2.2: glyph bucket reuse is keyed on `state.gesture.is_some()`
  (crates/kyanbasu-render/src/scene.rs:200), but pinch and Cmd-wheel zoom never open a gesture
  (crates/kyanbasu-core/src/tools.rs:137-166). So every pinch frame
  re-rasterizes every glyph at a new integer ppem (atlas churn), which is the opposite of
  "during a pinch the nearest bucket is reused". Fix: open/close a "Zoom" gesture on Pinch
  Start/End, or track a pinch flag in InputState and use it for reuse.
- N5 Demo document (native lib.rs:38) is dispatched as Origin::Ui. So every launch starts dirty
  ("Edited"), with an undoable "Edit" entry. Cmd+Z deletes the demo, and New/Open prompt to
  discard. Seed it through a non-history path (e.g. a staged Open-like reset) or clear history
  and mark it saved.
- N6 `dispatch_labeled` doc says expected_rev "checks document edits only", but the code rejects
  any batch, including editor-only ones (crates/kyanbasu-core/src/session.rs:302). Align the doc or the code.
- N7 Editor mutex held across file I/O (`Open`/`Save` incl. fsync) and full Scene::build/parley
  layout. An agent save of a big file stalls the synchronous TSX `dispatch` on the engine thread.
  Acceptable for M0; note it for the 10k-node budget.
- N8 Select-press on a multi-selection containing a locked node fails the whole PointerDown with
  Locked (crates/kyanbasu-core/src/tools.rs:304 `top_level` → `ancestry`), so the click doesn't even reselect.
- N10 No-op dispatches flood the change log: every successful batch bumps seq, logs an "Editor"
  entry, sends to subscribers and wakes renderers, even when nothing changed
  (crates/kyanbasu-core/src/session.rs:488-514). Probe: 5000 hovers that leave the hover unchanged
  move seq from 1 to 5001 and give `changes_since(1).resync_required == true`. At 60-120 Hz, mouse
  movement alone overflows the 4096 ring in about 35-70 s, so a polling agent almost always gets
  resync. Fix: when `!rebuild` and the state, meta and history are unchanged, return Ok with the
  current seq/rev without publishing, logging or waking. Optionally, keep editor-only changes out of
  the agent log, or coalesce them.
- N9 Atlas: the `Key.coords` hash uses DefaultHasher (fine in-process). The page binding for shape
  batches inherits the last glyph page (stream.rs:130), which is harmless but adds bind changes.

## Test coverage gaps
- No check that MCP results conform to the advertised output schemas (B1).
- No foreign-gesture preemption/recovery tests (B2 both routes, N1). Busy is tested only from the rejecting side.
- The undo/redo proptest (engine.rs:182) covers only create/rename/delete-root/move-x. It does not
  cover move_nodes reparenting, duplicate, gestures with cancel, and interleaved origins.
- No test that the live CanvasRenderer survives a format change or that atlas pages trim after a
  large text scene leaves (page_count is only asserted under pressure).

## Verified OK (no finding)
- Single mutation path: TSX writes only via `Kyanbasu.dispatch` (Origin::Ui). Canvas writes only via
  `Command::Input`/`SetViewportSize` (Origin::Input). The agent writes only via `Session::dispatch_labeled`.
  The renderer and Offscreen only read `Arc<RenderSnapshot>`. `Document` is shared via `Arc`, so
  published snapshots can't be mutated.
- Render handoff: ArcSwap publish inside the editor lock. Wakers and subscribers fire after publish,
  wakers outside the lock. `render()` does one `load_full`, `catch_unwind` + error clear, per-mount
  waker key and Drop unregister. Weak display-list identity prevents ABA on stream reuse.
- Undo/gesture: begin/commit/cancel segmenting, cancel restores pre-gesture nodes, roots, name and
  token. Retired ids are kept across undo/cancel. Batch atomicity comes from the draft clone. History
  splices only on success.
- HiDPI: camera/scissor/uniform use `frame.scale()`, hit-test and handles are in points
  (5/zoom radius), and the drag threshold is in view points.
- wgpu: buffers and pages are replaced, not leaked. Bind groups are rebuilt on growth or format
  change. Offscreen readback is padded and unmapped, with one private device reused.
