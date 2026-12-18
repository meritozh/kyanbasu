# Kyanbasu (キャンバス)

Kyanbasu is a macOS design tool built with nsh 0.10, TSX and Rust. The [architecture record](docs/architecture.md)
describes the shared editor commands for the UI and agents, and the native wgpu canvas.

## Verify

Run from the repository root with nsh 0.10.0 and Rust 1.100.1.

```sh
cargo test --workspace
cargo test --manifest-path ext/kyanbasu-native/Cargo.toml
nsh check
nsh test
```

## Run and package on macOS

```sh
apple-ship dev                                           # signed development session
apple-ship deploy --platform macos                       # build, sign and install locally
apple-ship ship --platform macos --channel developer-id  # package and notarize
```

## Connect an agent

Register the installed app as a stdio MCP server with Claude Code.

```sh
claude mcp add kyanbasu -- /Applications/Kyanbasu.app/Contents/MacOS/Kyanbasu --mcp
```

For a local deploy, substitute the absolute executable path under
`target/apple-ship/macos-dev/Kyanbasu.app/Contents/MacOS/Kyanbasu`.
The bridge launches the app by bundle ID if needed. It connects to the current
editor through `~/Library/Application Support/dev.kyanbasu.app/agent.sock`.
To isolate a session, set `KYANBASU_AGENT_SOCKET` to the same socket path in
both processes, inside a dedicated private directory.

The CLI uses the same tools. From the repository root after a local deploy, try

```sh
app="$PWD/target/apple-ship/macos-dev/Kyanbasu.app/Contents/MacOS/Kyanbasu"
"$app" --cli call get_document '{"depth":1}'
"$app" --cli call dispatch '{"commands":[{"type":"create_node","id":"badge","node":{"kind":"ellipse","width":64,"height":64}}]}'
"$app" --cli snapshot preview.png
```

Use `get_editor_state` for the current revision and change sequence. Pass
`expected_rev` to `dispatch` to reject stale batches and poll `get_changes`
with `since_seq`. A busy gesture can be retried after its owner finishes.
Finish gestures on the same connection that began them. Disconnecting cancels
an unfinished gesture, so include all events in a single CLI call.

`export_png` accepts a region such as `{"type":"viewport"}`,
`{"type":"node","id":"badge","padding":8}` or
`{"type":"rect","x":0,"y":0,"width":128,"height":128}`, a numeric `scale`,
an optional RGBA byte array for `background` and an optional output `path`.
Use absolute paths for file tools since they run in the app process.
