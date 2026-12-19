# Kyanbasu agent control and in-app ACP panel: decision record

Status: decided 2026-12-19, baseline c83b65f. Sources: `/tmp/kyanbasu-council/acp/explore-app.md` (code map, line refs)
and `/tmp/kyanbasu-council/acp/explore-acp.md` (live ACP probes). The first implement node copies this file to
`docs/agent-panel.md`; later nodes cite it as `docs/agent-panel.md §N`. Section numbers are stable.

## §1 Goal and non-goals

Goal: exactly one controller at a time (the user, or one agent); an in-app chat panel that drives Claude
(default) or Codex over ACP with the app as client and Kyanbasu's own MCP server as the agent's tools; external
MCP agents keep working through explicit `begin_work`/`end_work`; one Stop that always returns control to the user.

Non-goals (v1): per-controller view state (separate selection/camera for user and agent); hand-drag pan for a
read-only user; queued messages; model/effort pickers; session resume/history across app launches; thoughts, plans
and slash commands in the transcript; an app-local npm cache; a ticket handshake on the MCP socket; any edit to
`~/.claude`, `~/.codex` or T3 settings.

## §2 Control model (kyanbasu-core)

### §2.1 Types
```rust
// published inside EditorState (snapshot, get_editor_state, get_changes, TSX)
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Controller { #[default] User, Agent(AgentRef) }
pub struct AgentRef { pub id: String, pub name: String, pub kind: AgentKind }
#[serde(rename_all = "snake_case")] pub enum AgentKind { Acp, External }
EditorState { ..., control: Controller }
// unpublished, in Editor (not Draft): stopped: HashMap<String, bool /*notified*/>   // agent ids revoked by Stop
```
`AgentRef.id` equals `Origin::Agent{client}` of every connection that acts for it. External: `mcp-N` (minted per
socket connection, unchanged). ACP panel session: `acp-N` (minted by the app per ACP session, §6). `name` is the
MCP `clientInfo.name` for external agents (rmcp `context.peer.peer_info()`), `"Claude"`/`"Codex"` for ACP. No epoch:
turns are serialized by §7.5, so a release can never race a newer acquire by the same id.

Open/NewDocument rebuild the Draft (`session.rs:506-518`): carry `control` across like `viewport` (`:512-514`).

### §2.2 Transitions are Session methods, never public Commands
A public `Command` would let any MCP/TSX client forge control. Add a private variant
`#[serde(skip)] #[schemars(skip)] Command::SetControl(Controller)` that only these methods inject, so a transition
and its gesture cancel publish as one atomic batch through the existing `apply_locked` path (snapshot, seq, log
`Change`, subscribers, wakers). The gate lets `SetControl` through only when injected by these methods.

| Method | Effect |
|---|---|
| `acquire(a: AgentRef) -> Result<Controller, CommandError>` | Owner is `a.id`: idempotent Ok. Owner another agent: `agent_working{agent}`. Owner User with an open gesture: `busy{gesture_label}`. If `stopped` holds `a.id`: **External** -> if not yet notified, set notified and return `stopped_by_user`; if already notified (it has seen stopped_by_user on any call), remove the marker and grant (§5.2). **Acp** -> remove the marker and grant (the user's own Send is the go-ahead). Otherwise grant; log "<name> took control". |
| `release(id)` | If `id` owns control: cancel its open gesture (as its origin), owner = User, log "Control returned". Otherwise no-op Ok. |
| `revoke() -> Option<AgentRef>` | Stop. If an agent owns control: cancel its gesture, insert id into `stopped` (notified = false), owner = User, log "Stopped by user" with origin Ui. Synchronous, never waits on an agent. |
| `forget(id)` | Disconnect or ACP session teardown: `release(id)` and remove the marker. |

Stop keeps edits the agent already committed; they stay in history and the user can undo them.

### §2.3 Dispatch gate (replaces the lease block `session.rs:317-335` and narrows `:411-447`)
User origins are `Ui` and `Input`. `Origin::Cli` has no producer and is **deleted**; its tests use Ui/Input or an agent.

| Owner | Writer | Rule |
|---|---|---|
| User | user | Unchanged intra-user rules (coalescing, lost pointer-up, Busy between Ui and Input gestures). |
| User | agent | `stopped_by_user` if marked (and set notified), else `not_in_control` — for every dispatch, including camera/selection/simulate_input/undo. |
| Agent a | a | Full access with the existing own-gesture rules. |
| Agent a | other agent | `stopped_by_user` if marked (and set notified), else `agent_working{agent: a}`. |
| Agent a | user | Only `Command::view_only()`: SetCamera, ZoomToFit, SetViewportSize, SetHover, SetSelection, SetLayerExpanded, **Save** (Save writes no document content; the user may save mid-turn). Save still returns `busy` while the agent has an open gesture (standalone rule), so it never saves a mid-gesture draft. User `Input` uses viewer lowering (§4). Anything else (SetTool, edits, Undo/Redo, New, Open, CancelGesture) -> `agent_working{agent}`. |

`view_only()` is new and distinct from `editor_only()` (which contains SetTool). Reads (get_document, get_node,
query_nodes, get_editor_state, get_changes, hit_test, export_png without a path) are never gated.

Invariant: `gesture.is_some()` implies the gesture's origin belongs to the current controller. Acquire requires no
open user gesture; release and revoke cancel the agent's gesture. Busy can only arise within one controller.

New `ErrorKind` variants (snake_case like `command.rs:218-231`): `AgentWorking{agent}`; `NotInControl` ("call
begin_work first"); `StoppedByUser` ("The user stopped you. Stop working and wait for the user's instruction; call
begin_work only after they tell you to continue."); `UserOnly` (§5.4). `Busy` and `NoActiveGesture` stay.

### §2.4 Known hazard, accepted for v1
Selection, camera and hover are shared. A change of controller resets transient input, including Space and
modifiers, after any gesture rollback. A user selecting nodes or zooming during a turn changes what
the agent's `simulate_input` hits and what its delete/arrow keys act on. Documented in agent-api.md: agents should
prefer `dispatch` with explicit ids and world coordinates. Splitting view state is a snapshot/overlay redesign.

## §3 Deleted rules
`AGENT_GESTURE_LEASE`, `Editor.agent_activity` and the expiry block (`session.rs:17,68,247,317-335,574-582`); user
press preempting an agent gesture (`:419-420`, keep the owner's lost-pointer-up branch `:418`); silent ignore of
foreign agent move/up (`:426-428`); foreign `CommitGesture -> NoActiveGesture` (`:429`); Ui/Input cancelling any
gesture (`:430`); `InputState::allows_foreign_input` (`tools.rs:63-72`); `Origin::Cli`; the docs that describe them
(architecture.md:63-76,371-373,386,446-454,471; agent-api.md:75-76,90,304-319,357-363). Test fate per test is listed
below; follow this list, not explore-app §2 (which still describes an epoch and an older marker rule).

Test fates (baseline line refs):
- input.rs: delete `idle_agent_gesture_expires_on_foreign_dispatch` (525-548) and
  `user_can_preempt_agent_drag_and_late_input_is_harmless` (408-460), and replace them with: Stop revokes and cancels the agent drag;
  late move/up/commit return stopped_by_user; a user press during agent control only selects (after §4).
  Rewrite `foreign_gesture_allows_editor_input_but_rejects_lowered_edits` (213-269): the user's tool key and delete
  are rejected or ignored while an agent controls; wheel and hover stay. Rewrite `foreign_input_cannot_drive_a_drag_preview`
  (272-297) as "an agent without control gets not_in_control". Add acquire to
  `batched_agent_input_uses_the_draft_and_rolls_back_atomically` (300-339; its `seq == 0` at :331 shifts) and to the
  agent half of `lost_pointer_up_restarts_on_the_restored_scene` (500-522). `escape_rolls_back_explicit_agent_and_inspector_gestures`
  (463-497): the Ui half stays; the agent half becomes "Stop rolls back"; the other-agent case becomes agent_working.
  `preempting_a_pan_restores_the_camera` (550-559) becomes "revoke restores the camera of an agent pan".
  `zoomed_drag_is_in_view_points_and_blocks_unrelated_edits` (342-370): swap Cli for Ui/Input. The first four tests are unchanged.
- engine.rs: `gesture_and_busy` (131-179): use Ui vs Input for busy-within-user (drop the Cli CancelGesture case at :155).
  Swap Cli in `publish_and_ring` (:484) and `validation_and_ownership` (:524).
  `stale_inspector_edits_preserve_agent_paint_and_history` (623-690): acquire before the agent write (:642), release before the
  Ui edits (:652/:655), and update the seq values. Others unchanged.
- crates/kyanbasu-agent/tests/e2e.rs: tool count 13 -> 15 (:124); begin_work before every write; rewrite the Ui
  "Inspector" gesture block (185-213); the second connection's "Remote" gesture + undo Busy (325-338) -> agent_working;
  Ui CancelGesture + no_active_gesture (339-348) -> revoke + stopped_by_user; disconnect (350-361) also asserts that
  control returns to the user; shift the `get_changes` indices (238-244), since transitions are logged.
- New: acquire idempotent / agent_working / busy on an open user gesture; the stopped marker sequences of §5.2; read-only user
  can hover/zoom/select-by-command, but SetTool/Undo/edits -> agent_working; control is carried across Open/New.

## §4 User canvas input while an agent controls (viewer lowering)
Gating lowered commands fails: a Select press lowers to SetHover+SetSelection+BeginGesture+drag in one atomic batch,
and normal lowering writes the agent's `state.input` drag. Add `lower_view(event)` used for user `Input` when an agent
controls: PointerMove -> hover only; Wheel/Pinch -> camera (no gesture); PointerDown -> hit test then SetSelection
(Replace, Shift toggles), no BeginGesture, no drag; PointerUp -> nothing; PointerCancel -> clear hover; Key ->
ignored (Stop is a button). It never reads or writes `state.input`. Space/hand-drag pan is unavailable in v1.
Staging: node 1 ships an interim rule (user Input while an agent controls: Wheel/Pinch lowered as today, every other
event ignored as Ok no-op, `state.input` untouched); node 2 replaces it with full `lower_view`.
`canvas.rs:32-36` stops logging `agent_working`; the cursor shows default while read-only.

## §5 Agent MCP surface (kyanbasu-agent)

### §5.1 Tools
`begin_work{}` -> `session.acquire(AgentRef{id: origin client, name: peer_info().client_info.name, kind})`, returns
`Controller` or the error envelope. `end_work{}` -> `release(id)`. Tool count 13 -> 15. Descriptions say: call
begin_work before any write; reads never need control; after `stopped_by_user` stop and wait for the user.

### §5.2 Disconnect and Stop
`Connection::drop` (`tools.rs:120-136`) calls `session.forget(id)`. After Stop every write by that agent returns
`stopped_by_user` while the marker stands; any such rejection marks it notified. `begin_work` succeeds once the agent
has been notified (normal path: write -> stopped_by_user -> user says continue -> begin_work -> granted). An agent that
calls `begin_work` before writing is told once (stopped_by_user), and its next `begin_work` is granted.

### §5.3 One-shot CLI
Each `--cli call` is its own connection. If the call fails with `not_in_control`, the CLI calls `begin_work` and
retries once on the same connection; closing the connection releases. A CLI write therefore takes control from an
idle user; Stop only interrupts the in-flight call (each invocation is a fresh id). Documented.

### §5.4 ACP-kind connections (private listener, §6)
- `begin_work` returns Ok(Controller) if this ACP session currently holds control, else `not_in_control` with
  "control is granted when the user sends a message in the Kyanbasu panel". `end_work` is a no-op Ok; the turn
  end releases (§7.5).
- File guard: the `save` and `open` tools, `export_png` with a `path`, and any `dispatch` batch containing
  `Save`, `Open` or `NewDocument` return `user_only` ("file and document lifecycle actions are the user's; ask the
  user"). `export_png` without a path (inline image) stays allowed. This is what makes §7.7 auto-approval safe: no
  Kyanbasu tool can write outside the app for an in-app agent.
- The bridge never launches the app when `KYANBASU_NO_LAUNCH=1` (`client.rs:32-44`).

## §6 Identity: a private listener per ACP session
Before `session/new`, the app binds a fresh socket in the existing private 0700 directory with the hardened `bind()`
(`lib.rs:50-100`, random name, 0600, peer-UID check) and passes it to the MCP entry via env
`KYANBASU_AGENT_SOCKET=<path>` (honoured by `socket_path()` `lib.rs:27-33`, env forwarding verified for both adapters).
Every connection accepted on it is `Origin::Agent{client:"acp-N"}`, kind Acp. API in kyanbasu-agent:
`serve_private(agent: AgentRef) -> Result<PrivateListener>`, hung off the already-started agent server (its global
session, shared exporter and tokio runtime from `kyanbasu_agent::start`); `path()`; Drop stops accepting, aborts its
connections, unlinks the socket and calls `forget(id)`. Dropping it is the fence for a
dead session. The main socket stays external-only. No wire change, no secret in TSX or logs. A same-UID process could
find the path; it could equally call begin_work on the main socket, so no ticket is added.

## §7 ACP client (new crate `crates/kyanbasu-acp`)

§7.1 Dependencies: `agent-client-protocol = { version = "=5.9.0", features = ["process"] }` (schema 1.25.0 via
Cargo.lock), tokio as kyanbasu-agent already uses it, kyanbasu-core, kyanbasu-agent, serde_json. No other new crates.
Adding it must not change any already-locked version in `Cargo.lock` (node 3) or `ext/kyanbasu-native/Cargo.lock`
(node 4); diff the lockfile before and after. If it would, stop and report instead of upgrading anything.

§7.2 Runtime: own thread with a current-thread tokio runtime (probe proved `Client.v1().connect_with(AcpAgent)` works
there with a Send future), process-global `OnceLock` like `kyanbasu-agent::start`. Sync `Handle` API for the engine
thread: `send(text)`, `stop()`, `respond(request_id, option_id)`, `select(Claude|Codex)`, `shutdown()`,
`subscribe() -> Receiver<PanelState>`. Never block in a dispatch handler; permission responders move into `cx.spawn`.

§7.3 Adapter specs (`AgentSpec{name, program, args, env}`, injectable for tests):
- Claude (default): `npx -y @agentclientprotocol/claude-agent-acp@0.118.1`.
- Codex: `npx -y @zed-industries/codex-acp@0.16.0 -c features.shell_tool=false -c web_search="disabled"`.
- `npx`: inherited PATH first; else `$SHELL -lic 'command -v npx'` once (last line, absolute path) and prepend its
  dir to the child PATH; else error "npx not found" in the panel.
- MCP command: `std::env::current_exe()` with args `["--mcp"]`; env `KYANBASU_AGENT_SOCKET`, `KYANBASU_NO_LAUNCH=1`.
  Server name `kyanbasu_panel` (distinct from any user-registered `kyanbasu`). The nsh development host
  supports the same entry point (§9).

§7.4 Session setup (lazy, on the first Send, with status `starting`; control is NOT held while starting; 60 s
timeout): spawn, `initialize` (V1), create cwd `~/Library/Application Support/dev.kyanbasu.app/agent` (empty, no
project files), `serve_private`, `session/new` with the MCP entry. Claude: `_meta.claudeCode.options = {tools: [],
strictMcpConfig: true, settingSources: ["user"], allowDangerouslySkipPermissions: false}`, then
`set_config_option mode=default`. Codex: ensure mode `read-only`. **Before every prompt** confirm the current mode is
`default` (Claude) / `read-only` (Codex); otherwise refuse to send and show the error (fail closed).

§7.5 Turn: Send is accepted only when idle -> `acquire(AgentRef{id:"acp-N", name, kind: Acp})` (on error show it,
no prompt) -> `session/prompt` -> stream -> on any reply (every StopReason), RPC error, decode error or child exit:
`release(id)`. One turn at a time; Send is disabled while starting/running/stopping.

§7.6 Stop: `Handle::stop()` calls `session.revoke()` synchronously on the caller thread (also works for external
agents), then queues Cancel: answer every pending permission `Cancelled`, send `session/cancel`, keep draining the
prompt. Send stays disabled until the prompt resolves or the connection is torn down. Any valid terminal
StopReason ends the turn and preserves the session, including a natural `end_turn` racing cancellation.
This relies on the adapter finishing its tool calls before replying. On timeout (10 s), RPC failure or
invalid reply, drop the connection and private listener. The next Send starts a fresh session and the
transcript notes "previous conversation context was lost".

§7.7 Permissions. Auto-select the `allow_once` option only when the request is positively a tool of our server:
Claude `toolCall._meta.claudeCode.mcpServer.name == "kyanbasu_panel"`; Codex `rawInput.server_name ==
"kyanbasu_panel"` and `rawInput.request._meta.codex_approval_kind == "mcp_tool_call"` (shapes in
scratch/claude-user.log:13, fixture-allow.log:8). Everything else (shell, apply_patch, other servers, unknown shapes)
goes to the panel with only the `allow_once`/`reject_once` options; never select `allow_always`/`reject_always`; if
no once-option exists, offer Deny -> `Cancelled`. Pending requests keep the agent in control; Stop/teardown answer
`Cancelled`.

§7.8 Transcript (Rust-owned; survives TSX hot reload): items `User{text}`, `Agent{text}` (AgentMessageChunk
appended), `Tool{id,title,status}` (upsert by toolCallId), `Permission{id,title,detail,options,state}`,
`Notice{text}` (non-end_turn stop reasons, errors with ACP code/message, context-lost). Thoughts, plans, commands,
usage and unknown variants ignored. `PanelState{agent, status: idle|starting|running|awaiting_permission|stopping|
error, error?, items}` published coalesced at most 20 Hz. No auto-retry, no silent model or provider switch.

§7.9 Process lifecycle: `AcpAgent` puts the child in its own process group and SIGKILLs it on drop; `shutdown()`
drops sessions and listeners; TSX calls it from `Application.on("quit")`. On a crash the adapters see stdin EOF.
Switching agent is allowed only when idle; it tears the session down and clears the transcript.

§7.10 Tests (no node, no network): a `[[test]] harness = false` target that re-execs itself with an env switch as a
scripted fake ACP agent over stdio. Cover: initialize/new/mode check (and fail-closed on wrong mode); streamed
chunks; tool upsert; our-server permission auto-approved with allow_once; foreign permission surfaced and answered;
Stop during a pending permission -> Cancelled + rollback + stopped_by_user for a late private MCP commit;
preserve the session on a racing end_turn; release on each StopReason
and on child exit; drain timeout -> teardown and fresh session; no child left after drop.

## §8 Agent panel UI (ext/kyanbasu-native + TSX)
- bridge.rs: signals `control()` = `{owner:"user"|"agent", agentId?, agentName?, kind?:"acp"|"external"}` and
  `agentPanel()` (PanelState). Functions: `agentSend(text)`, `stop()`, `agentRespond(id, optionId)`,
  `agentSelect("claude"|"codex")`, `agentShutdown()`, `testAcquire(name)` (succeeds only in the
  `nsh-app-kyanbasu-native-test` exe, same check as `lib.rs:21-26`). `stop()` calls `session.revoke()` directly, then
  cancels any ACP turn. The panel handle exists in every exe (including the test exe) and spawns nothing until the
  first Send; `agentPanel()`/`agentSelect` work without an adapter. Private listeners need the agent server, which is
  absent in the test exe, so Send there reports an error, and tests never send.
- Layout: a toggleable right column `Agent` (w-80) after the Inspector, toggled from the Toolbar, open by default;
  Window minSize width 880 -> 1120. The Toolbar always shows a control strip when an agent controls ("<name> is
  working", Stop), so Stop is reachable with the panel hidden and for external agents.
- Panel: Select Claude|Codex (default Claude, disabled unless idle); transcript `List` (alignment bottom,
  autoscroll); agent text in `TextView` markdown with `streaming:true`; tool rows with status; permission rows with
  one button per offered once-option; composer `Input multiline submitBehavior="submit"`; Send (disabled unless idle
  and no other agent controls — no auto-revoke; the user presses Stop first) and Stop. Send calls `endScrub()` first.
- Read-only gating on `canEdit = control().owner === "user"`: Toolbar tools, undo/redo; menu New/Open/Undo/Redo
  (Save stays enabled); Layers rename/move/lock/visibility (expand and select stay); every Inspector control
  (`readonly`/`disabled` threaded through Field/Numeric/Choices/paint buttons/PercentSlider). `editor.ts` dispatch
  does not alert on `agent_working`.
- nsh tests: read-only state via `testAcquire` (tools and inspector disabled, layer select still works), Stop restores
  editing, panel renders with Claude default and switches to Codex without spawning anything. DESIGN.md gains a
  section for the panel and control strip.

## §9 Verification and fallbacks
| Check | Evidence | Fallback or limitation |
|---|---|---|
| `current_exe()` answers `--mcp` under `apple-ship dev` | Verified with Claude and the Codex adapter | Same command as the deployed app |
| `npx`/`node` resolvable from a Finder/`open` launch | smoke node (deployed app) | §7.3 login-shell lookup; panel error |
| Adapters exit on stdin EOF after an app crash | Claude exited, active Codex survived SIGKILL of the app | Normal Quit tears down both adapters |
| Claude MCP server name match in `_meta` with our name | ACP node (fake) + smoke node (real) | unrecognised -> user is asked (safe default) |
| Signed-in Codex model calls | One edit reported, subsequent calls rejected upstream (§11) | Report the error without switching models or editing `~/.codex` |
| Adding agent-client-protocol leaves existing lock pins unchanged | ACP node (root lock), panel node (ext lock) | stop and report; never upgrade |
| Adapter finishes old tool calls before the terminal reply | Late writes rejected after Stop, before reacquisition | A noncompliant adapter could send an old write after the next turn acquires the same identity |
Not relied on: adapters restarting a closed MCP bridge (we only close bridges when tearing the whole session down).

## §10 Rejected options
- Keeping a lease or preemption next to explicit control: two ownership sources; Stop/disconnect replace them.
- Public `Command::Acquire`: forgeable by any client.
- Single socket + ticket preamble; rewriting clientInfo in the bridge: wire changes; same-UID threat unchanged.
- Per-request epoch captured at MCP ingress: the drain rule (§7.6) closes the race without plumbing an epoch
  through dispatch; teardown fences the rest.
- Asking the user for every Kyanbasu tool call: unusable (Claude asks even for harmless tools); the §5.4 file guard
  lets us auto-approve only our server instead.
- Tabbed sidebar (hides inspector or approvals) and bottom dock (costs canvas height; long lines read poorly).
- Auto-revoking another agent on Send: hidden preemption; Stop is explicit.
- App-local npm cache: extra env and registry mismatch risk (ENOTCACHED seen); exact versions already pin it.

## §11 Risks
The four initial signed-in Codex probes failed upstream (`model_not_found`). A later run reported
one successful edit, then two model rejections before tool execution. The signed-in file permission
check remains unverified. With isolated local model responses, the real Codex adapter executed canvas
edits and requested permission for `apply_patch`
([native verification](reviews/agent-panel-smoke.md)). The first npx start took 9-15 s. Claude
`settingSources:["user"]` may load user hooks/plugins. Codex keeps the user's globally configured MCP servers, and
apply_patch/view_image stay available. The panel can only mediate requests the adapter sends. The shared selection/camera hazard
(§2.4). A CLI write takes control from an idle user (§5.3). A same-UID process can attach to the private socket.

## §12 Defaults chosen that deserve user sign-off
User may Save during agent control. The in-app agent cannot save/open/new/export-to-path (`user_only`). `Origin::Cli`
removed. CLI auto-begin_work on `not_in_control`. Send while another agent works requires Stop first. Wheel/pinch only
for read-only pan. Stop keeps committed edits. Panel is a toggleable 4th column with minSize 1120. `testAcquire`
test hook.

## §13 Nodes (serial, workspace root)
1. control-core: §2, §3, §4 interim rule, §5.1, §5.2 + all core/e2e test rewrites; copy this file to
   docs/agent-panel.md; update architecture.md.
2. agent-acp-hooks: full §4 viewer lowering, §5.3, §5.4, §6; agent-api.md control sections.
3. acp-client: §7.
4. agent-panel: §8 (+ §9 current_exe check).
5. live-smoke: real adapters driven through the panel by GUI automation (cua-driver), §9 checks; any check that cannot
   run is reported as not run; agent-api.md/README final.
