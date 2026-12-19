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

**Codex tool execution and node creation were not run** because inference failed before a tool call.
No model switch or global configuration edit was made. The ACP formatter previously discarded
`data.message`, leaving only the first line. A regression test failed on that output and passed
after preserving the message without displaying the rest of the data object.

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
