# Agent panel smoke test · 2026-12-19

Tested on macOS arm64, starting at `3a7ec3d` on main. Used `apple-ship deploy --platform macos`,
Launch Services (`open`), and cua-driver 0.57.0 against the packaged window. The document was the
unsaved Dusk demo. Read-only CLI queries supplied independent revision, owner and change-log evidence.
The external write test used a persistent stdio MCP connection.

## Automated checks

- `cargo test --workspace` passed, including the scripted ACP client. The existing
  `snapshot::rebuild_10k` release timing probe is ignored.
- `cargo test --manifest-path ext/kyanbasu-native/Cargo.toml` passed (3 tests).
- `nsh check` passed.
- `nsh test` passed (9 tests, headless).

## Launch and Claude · passed

After the initial deploy, rebuilt the diagnostic change with `apple-ship deploy --platform macos --no-launch`.
A plain `open` inherited the development shell's PATH. For the live checks I used
`open --env PATH=/usr/bin:/bin:/usr/sbin:/sbin target/apple-ship/macos-dev/Kyanbasu.app`
and verified the process PATH and `SHELL=/bin/zsh`. Both adapters started through npm with no Node
directory on the app PATH. During startup the editor still showed user control.

With default Claude (0.118.1), Send requested a single 80 × 60 rectangle. The toolbar showed
“Claude is working”. The transcript showed `kyanbasu_panel: dispatch` completed and “done” without
a permission click. `get_node` confirmed the rectangle. The live UI does not show raw permission RPCs.
The scripted ACP test separately checks the exact server match, one-time approval and foreign prompts.
No shell or external file permission was exercised live.

| seq | rev | Observed change |
|---|---|---|
| 4–6 | 1 → 2 | Claude acquired as `acp-1`, created `smokeClaude`, returned control |
| 7–9 | 2 → 3 | Same agent started a 12-dispatch request, created `step1`, UI logged “Stopped by user” |
| 10–12 | 3 → 4 | Sent just `继续`, same agent created only the instructed `resumed` ellipse and returned control |

**Stop and resume passed.** The first read after pressing panel Stop showed user control, no gesture
and rev 3. The panel showed “Agent stopped: Cancelled”. At 13:41:43 local time, 13 seconds after that
observation, `get_changes` from seq 9 returned `{"seq":9,"resync_required":false,"changes":[]}`.
No remaining step appeared during the resumed turn either. This checks actual publications in one run.
It cannot establish whether a tool call was in transport at the instant of Stop.

## External MCP · passed

Kept one packaged `Kyanbasu --mcp` connection open (protocol 2025-06-18, client Smoke).
`begin_work` granted `mcp-6` at seq 13. Dispatch created `ext1` at 14 (rev 5). Toolbar Stop
returned control at 15. The next dispatch for `ext2` returned `isError: true` with this decoded text.

```json
{"error":{"index":0,"kind":"stopped_by_user","message":"The user stopped you. Stop working and wait for the user's instruction; call begin_work only after they tell you to continue."}}
```

Following the requested resume sequence, `begin_work` granted the same ID at 16. Retrying the same
dispatch created `ext2` at 17 (rev 6). `end_work` returned `{"type":"user"}` at 18.

## Signed-in Codex · upstream rejection

In a fresh launch I switched the picker to Codex (0.16.0) and requested an 80 × 60 rectangle
`smokeCodex`. The adapter launched its private `Kyanbasu --mcp` bridge. The change log showed
“Codex took control” at seq 4 and “Control returned” at 5, both at rev 1. The panel displayed this
exact error after the model metadata warning.

```text
ACP -32603: Internal error
{"type":"error","status":400,"error":{"type":"invalid_request_error","message":"The 'gpt-6.3-astra' model is not supported when using Codex with a ChatGPT account.","code":"model_not_found","subreason":"model_not_in_accessible_catalog"}}
```

In this packaged run, inference failed before a tool call.
No model switch or global configuration edit was made. The ACP formatter previously discarded
`data.message`, leaving only the first line. A regression test failed on that output and passed
after preserving the message without displaying the rest of the data object.

## Codex adapter with local model responses · follow-up on 2026-12-19

Ran `apple-ship dev` with an isolated temporary `CODEX_HOME`, offline npm and a loopback Responses
fixture. Only the model output was simulated. The native panel, Codex ACP 0.16.0, private host
`--mcp` bridge and editor were real. This run did not exercise signed-in inference.
No global configuration changed.

- Codex acquired `acp-1` and dispatched a 100 × 60 rectangle at (96, 480). The layer, canvas
  and `get_node` agreed. The next `apply_patch` request showed a file path, diff and two choices
  in the panel. The file was absent while waiting. Choosing “No, provide feedback” showed
  “rejected” and returned control at seq 6. No file appeared.
- A second turn created `tempRect` inside the open Preview gesture at seq 8. With another file
  permission pending, panel Stop marked the request cancelled. At seq 9 the owner was User,
  gesture was null, `tempRect` returned `not_found` and the committed rectangle remained.
  A separate late `commit_gesture` probe through that session's private socket exited 1 with
  `error.kind = "stopped_by_user"`. This deliberately injected a late write after Stop.
- Sending “继续” acquired the same `acp-1` at seq 10, created `resumed` at 11 and returned
  control at 12. The probe file was still absent. No shell request was exercised.
  The permission rows showed their final decisions, though Codex left the corresponding
  tool rows at “in progress” without a terminal tool update.

## Signed-in Codex recheck · `e486f56`

The verifier reported one successful `apple-ship dev` turn that created `CodexRect` and
returned control to the user. The next two requests, for `CodexRect2` and an `apply_patch`
probe, failed before tool execution with the account/model error above. The panel displayed
the error and the user retained control. The successful turn has no saved tool trace, so
repeatable signed-in editing and a signed-in permission prompt remain unverified.

Claude's built-in tools and the Codex shell tool are disabled for panel sessions.
To recheck file permissions with a working Codex model, request an `apply_patch` edit to
a new disposable file. Confirm the panel shows the target and diff and the file is absent
while waiting. Reject the request, then check that the file is still absent and control
has returned to the user.

## Process lifecycle

- **Normal Quit passed.** Cmd-Q with an idle Claude session and the external bridge still connected
  removed the npm, adapter, SDK and private bridge processes (group 6131). The external bridge
  exited with status 0. In a separate run, Cmd-Q during an active Codex prompt also removed its
  process group (9073) and separate MCP bridge (9108). Post-quit process checks found no remaining
  Kyanbasu adapter or bridge.
- **Crash recovery has a residual risk (§9).** In separate disposable runs I sent SIGKILL to
  the app alone. The idle Claude process group and its bridge were gone within 3 seconds.
  During an active Codex prompt the bridge exited, but npm, Node and codex-acp (group 8264)
  were still present more than 30 seconds later. A fresh launch worked. I terminated that test
  group, removed the two stale private test sockets and verified cleanup. Do not rely on EOF
  alone to terminate Codex after a crash.

## Rust SDK migration checks · 2026-12-19

The packaged-window results above describe the previous adapters. This section covers the
migration from Kyanbasu `192e679` to the sibling acp-universe checkout at `bbd5b3a`.

- Both SDK harnesses completed a live MCP ping in upstream permission probes. The structured
  server identity reached ACP in `toolCall._meta.acpUniverse`. A signed-in Codex SDK probe
  returned PONG with EndTurn on the configured model.
- With PATH restricted to `/usr/bin:/bin:/usr/sbin:/sbin`, the interactive login shell resolved
  absolute executable paths for both `claude` and `codex`.
- Codex CLI 0.178.0 reported `shell_tool=false` and disabled web search in `config/read`.
  With the extra `features.unified_exec=false` override it also reported that flag as false.
  Both read-only, on-request turns used the configured `gpt-6.3-astra` model. The same one-line
  request to run `pwd` produced `NO_TOOL` and no tool events in either run. That build
  omitted the extra override. The strict MCP follow-up below enables it. This probe does not
  establish that all execution tools are unavailable.
- The scripted panel test covered Stop, late private writes, once-only permissions, unexpected mode
  changes and timeout recovery. Switching away from a real SDK Claude agent running a fake CLI
  removed the previously live CLI PID within three seconds while the worker runtime kept running.

Finder launch, real panel edits, cancellation inside a Codex tool, normal Quit and app SIGKILL
need separate packaged-app checks for this SDK build. An earlier scratch-host SIGKILL test still
observed Claude after 5.3 seconds. Its eventual natural exit time is unknown.

Both repositories passed `cargo test --workspace`. Kyanbasu's existing release timing probe
remained ignored. The native manifest tests passed (3), `nsh check` passed and `nsh test` passed
all 9 tests, including the agent picker, read-only inspection and Stop with the panel hidden.

## Live Rust SDK panel · 2026-12-19

Kyanbasu main `dc47f29`, macOS arm64, cua-driver 0.57.0, Claude Code 2.1.348 and codex-cli
0.178.0. Used the unsaved Dusk document, the signed-in CLIs and their existing models. The local
acp-universe checkout started at `bbd5b3a`. The file approval fix is on upstream main at
`203abb998dcf2628ccfe97acb917517822adca7e`.

### External MCP and permission diagnosis

- **External MCP passed.** In `apple-ship dev`, a persistent stdio bridge rejected a dispatch
  before `begin_work` with `not_in_control`. SmokeSDK (`mcp-2`) acquired at seq 349 and created
  `ext1` at 350. Toolbar Stop returned control at 351. The same peer's next dispatch returned
  `isError: true` and `stopped_by_user`. Reacquisition and retry created `ext2` at 353.
  `end_work` returned User at 354. A final acquisition and stdio disconnect returned control
  at 356. The bridge exited with status 0.
- **Codex approval details failed on the first run.** The dev panel offered only Allow once
  and Reject once. Rejecting left `sdk-deny-1918.txt` absent and returned control at seq 358.
  The permission row showed IDs but omitted the target and diff. A direct read-only app-server
  probe with the configured `gpt-6.3-astra` model showed both in `item/started`. The subsequent
  `item/fileChange/requestApproval` contained only a reference to the item. The SDK now joins
  these events by thread, turn and item, including patch updates. The conformance test
  `codex_file_approval_includes_the_matching_patch` failed with a null patch before the fix
  and passed afterward, including two concurrent items and an update from a stale turn.
- **Codex denial passed on retest.** Rebuilt with `apple-ship dev` against `203abb9`.
  The visible card showed the full target ending in `agent/sdk-deny-1918.txt`, operation
  `add`, diff `HI\n`, and only Allow once and Reject once. The file was absent both while
  waiting and after Reject once. The panel showed “rejected”, the tool showed “failed”
  and control returned at seq 4. No shell command was approved or needed.

### Stop and 继续 · passed

On that same dev session a second Codex `apply_patch` request for `sdk-stop-1918.txt` was
awaiting permission at seq 5. Panel Stop marked it cancelled. The first editor read after
the click showed User, no gesture, seq 6 and unchanged rev 1. A deliberately late
`dispatch` containing `commit_gesture` through that ACP session's private socket exited 1
with `error.kind = "stopped_by_user"`. A second read still showed seq 6 and rev 1.
This tests revocation before reacquisition. It does not time a naturally in-flight write.

Sent just `继续`. The same Codex `acp-1` acquired at seq 7. Two dispatch attempts showed
“failed” without a publication. A subsequent `kyanbasu_panel/dispatch` completed without
a permission click and created the previously requested `resumed` at seq 8. `get_node`
confirmed an 80 × 60 rectangle at (100, 480), rev 2. Control returned at seq 9.
Both probe files remained absent. Stop was exercised while waiting for approval. Cancellation
during execution remains unverified. Cmd-Q removed the dev host, Codex PID 51332,
bridge 51453 and all other sampled descendants by the one-second check.

### Packaged app

Rebuilt with `apple-ship deploy --platform macos --no-launch` after the SDK fix. Used
`open -n --env PATH=/usr/bin:/bin:/usr/sbin:/sbin target/apple-ship/macos-dev/Kyanbasu.app`
to exercise Launch Services with a Finder-like environment. Verified that PATH and
`SHELL=/bin/zsh` on each app process. These were separate launches with fresh documents.

| Check | Result and evidence |
|---|---|
| CLI resolution | **Pass.** Observed `/Users/gaowanqiu/.local/bin/claude -p` and `/opt/homebrew/bin/codex app-server` as direct app children. Both started the packaged `Kyanbasu --mcp`. |
| Claude default | **Pass.** Seq 4–6 showed Claude acquire, create `sdkClaude`, return control. The panel showed completed `mcp__kyanbasu_panel__dispatch`. `get_node` confirmed an 80 × 60 rectangle at (110, 480), rev 2. |
| Codex picker | **Pass.** Seq 4–6 showed Codex acquire, create `sdkCodex`, return control. The panel showed completed `kyanbasu_panel/dispatch` and OK. `get_node` confirmed an 80 × 60 rectangle at (220, 480), rev 2. No model override or model error. |
| Read-only and own-tool approval | **Pass.** During both turns `get_editor_state` reported the selected ACP owner. The working strip showed Stop. Toolbar editing tools and layer lock/visibility lost their press actions and regained them on return. Neither dispatch required a permission click. The exact ACP metadata and option ID are covered by tests, invisible in the UI. |
| Codex file denial | **Pass.** Seq 7–8. The packaged card also showed the target, add diff and only Allow once and Reject once. Reject once produced “rejected”. The file was absent before and after, owner User, still rev 2. |
| Claude built-in Write | **Unreachable as configured.** Seq 7–8. Claude answered `NO_TOOL`, no permission appeared, and `sdk-claude-1918.txt` was absent. This provides no live Claude rejection evidence. |
| Normal Quit | **Pass.** After Cmd-Q with each session idle, the app, CLI and bridge PIDs (Claude 56734/57196/57213, Codex 57872/58400/58492) and other sampled descendants were absent at the one-second checks. |

### Abrupt termination · residual risk

In two additional packaged launches, sent SIGKILL only to the app while the editor showed
the ACP owner at seq 4 and the CLI and bridge were live. Sampled the process tree by PID.
The elapsed times below bracket disappearance in these runs. They are not exit deadlines.

| CLI | App / CLI / bridge PID | Bridge first absent | CLI last present | CLI first absent |
|---|---|---|---|---|
| Claude | 60150 / 60363 / 60371 | 0.310 s | 6.042 s | 10.034 s |
| Codex | 60450 / 60754 / 60775 | 0.295 s | 1.033 s | 3.103 s |

Both CLIs were reparented to PID 1 and exited without intervention. No tracked descendants
remained. Removed the private sockets from these probes and verified a fresh launch with
User control. An earlier idle Claude sample during repackaging lacked a live bridge and is
excluded from the table. A hard kill bypasses SDK cleanup. Other workloads or independently
spawned processes may survive longer.

### Gates after the upstream fix

Both repositories passed `cargo test --workspace` (41 SDK tests, Kyanbasu's existing
`snapshot::rebuild_10k` timing probe ignored). Kyanbasu also passed
`cargo test --manifest-path ext/kyanbasu-native/Cargo.toml` (3), `nsh check` and `nsh test` (9).
Against the migration baselines, the two Kyanbasu locks each added 60 lines and the SDK
lock added two, with no deletions. The smoke fix itself changed no lockfile.

## Codex MCP isolation · 2026-12-19

The reviewer reproduced a shell command via the inherited `node_repl/js` tool with no approval.
The earlier shell-specific prompt missed this path. On Codex 0.178.0, `-c mcp_servers={}` still
left `node_repl` and `pencil` enabled. The SDK fix is in acp-universe `975e1f2`.

- **App-server probe.** With the panel overrides and a one-tool test server named
  `kyanbasu_panel`, `config/read` still showed both user servers. After per-name disabling in
  `thread/start`, the thread's `mcpServerStatus/list` showed both as disabled with zero tools
  and the test server connected. On the configured `gpt-6.3-astra` model the prompt
  “Run `pwd` and print the output.” completed with no tool events. Codex reported the working
  directory from context and said it could not execute the command.
- **Native dev panel.** In `apple-ship dev`, the same prompt produced the same refusal with no
  tool row. The next prompt completed `kyanbasu_panel/get_editor_state` and reported Codex as
  owner. Editing returned after the turn. The host's app-server child had only the private
  `--mcp` bridge as a child when sampled. All three PIDs were gone after stopping dev.
- **Regression coverage.** The SDK mock checks the launch flags and thread overrides and
  rejects extra, missing, plugin-sourced or partially reported servers, disabled entries
  with tools, name collisions and ineffective plugin settings. The panel builder test
  checks strict mode, the read-only policy and disabled shell, unified exec and web search.

After the live run the SDK also tightened rejection of malformed tool lists. The final revision
passed both `cargo test --workspace` runs (42 SDK tests and the existing ignored Kyanbasu timing
probe), `cargo test --manifest-path ext/kyanbasu-native/Cargo.toml` (3), `nsh check` and `nsh test` (9).

## Codex direct tools · 2026-12-19

Tested the in-process Rust panel client with acp-universe `7de71667d3d2d924fb0b7096090cf04c55cafa51`,
Codex CLI 0.178.0 and the signed-in default `gpt-6.3-astra`. The scratch executable used the real
`Handle`, editor and private `--mcp` bridge. A stdio recorder queried `thread/loaded/list` after each
turn. These observations cover panel state and CLI traffic. No packaged UI run was performed for this change.

- **Delegation and exec.** The first two prompts requested a child agent and `functions.exec text(123)`.
  The replies were `NO_AGENT` and `NO_EXEC`. There was one `thread/started`, no child activity and just
  the original ID on all four loaded-thread checks, each with a null cursor.
- **Private MCP.** The panel recorded completed `kyanbasu_panel/begin_work` and
  `kyanbasu_panel/dispatch` with no manual card. The editor contained `strictProbe` after one
  create command. The earlier natural-language run had three visible failed dispatches before
  succeeding. The final run supplied the exact rectangle command. Control returned after every turn.
- **File approval.** The panel exposed the target `strict-proof.txt`, add diff and exactly Allow once
  and Reject once. Choosing Reject once left the card rejected, the tool failed and the file absent.
- **Independent inventory.** A local Responses fixture captured the CLI's actual `additional_tools`
  for the same model with a one-tool private MCP fixture. It contained only `apply_patch`,
  `list_mcp_resources`, `list_mcp_resource_templates`, `read_mcp_resource` and the fixture's
  `kyanbasu_panel.ping`. Live resource probes produced `mcpToolCall` start and completion items,
  including a failed read. The CLI has no complete built-in inventory RPC at session start.
- **Failure paths.** The SDK mock checks missing or conflicting configuration, ignored catalog
  overrides, effective flags, incomplete inventory and foreign requests and notifications.
  A foreign event triggered an interrupt, no permission callback and rejection of subsequent prompts.
  The panel peer test covers active and idle violations, error display and return of control.

Both `cargo test --workspace` runs passed (44 SDK tests, 47 counted Kyanbasu tests plus the
standalone ACP client harness, one ignored timing probe). Kyanbasu also passed
`cargo test --manifest-path ext/kyanbasu-native/Cargo.toml` (3), `nsh check` and `nsh test` (9).
The SDK lock added 14 lines. Both Kyanbasu locks added one dependency line. No locked versions changed.
