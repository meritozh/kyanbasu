# Kyanbasu agent API

The running app serves 13 MCP tools. Every tool calls `kyanbasu_core::Session`, the same
object the toolbar, layers panel, inspector and canvas input use. An agent therefore sees and edits
the document the user is looking at. Sources: `crates/kyanbasu-agent/src/tools.rs`,
`crates/kyanbasu-core/src/{command,model,snapshot,session}.rs`. The tool list and the example flows below are
exercised by `crates/kyanbasu-agent/tests/e2e.rs`.

## Connect

The app listens on a Unix socket: `~/Library/Application Support/dev.kyanbasu.app/agent.sock`
(directory 0700, socket 0600, same-UID peers only). Override the path with `KYANBASU_AGENT_SOCKET` in both
the app and the client. Use a private directory; the app refuses a shared one such as `/tmp`.

MCP clients speak stdio. The app binary doubles as a bridge: `Kyanbasu --mcp` copies stdin/stdout to the
socket and starts the app with `open -b dev.kyanbasu.app` if the socket is missing (15 s timeout).

Executable paths:

| Build | Path |
|---|---|
| `apple-ship deploy --platform macos` | `<repo>/target/apple-ship/macos-dev/Kyanbasu.app/Contents/MacOS/Kyanbasu` |
| Installed app | `/Applications/Kyanbasu.app/Contents/MacOS/Kyanbasu` (path assumed from the standard install location; not checked on this machine) |

### Claude Code

```sh
claude mcp add kyanbasu -- /Applications/Kyanbasu.app/Contents/MacOS/Kyanbasu --mcp
```

or in `.mcp.json` (project) / `~/.claude.json`:

```json
{
  "mcpServers": {
    "kyanbasu": {
      "command": "/Applications/Kyanbasu.app/Contents/MacOS/Kyanbasu",
      "args": ["--mcp"]
    }
  }
}
```

### T3 Code

T3 Code stores MCP servers as `{ name, server: { command, args, env } }`. Ask an agent with T3 access to call
`t3_mcp_server_update`, or enter the same fields in its MCP settings:

```json
{
  "name": "kyanbasu",
  "server": {
    "command": "/Applications/Kyanbasu.app/Contents/MacOS/Kyanbasu",
    "args": ["--mcp"]
  }
}
```

The `claude mcp add` syntax was checked against `claude mcp add --help`. The T3 shape follows the
`t3_mcp_server_update` tool schema. Neither registration was run end to end; the socket path was exercised through
the CLI and the e2e test.

### CLI

The same tools without an MCP client. Output is the tool result as JSON.

```sh
app=/Applications/Kyanbasu.app/Contents/MacOS/Kyanbasu
"$app" --cli call get_document '{"depth":1}'
"$app" --cli call dispatch '{"commands":[{"type":"set_tool","tool":"rectangle"}]}'
"$app" --cli snapshot view.png     # export_png, viewport, scale 1; prints {width,height,rev}
```

A CLI call is one connection. A gesture left open when the connection closes is cancelled, so send the whole
gesture in one `dispatch` or `simulate_input`.

## Conventions

- **Units.** Points, y down. Node `x`/`y` are relative to the parent frame. `bounds` in query results are world
  coordinates. Camera and `space: "view"` are view points.
- **Colours.** `#rrggbbaa`, nine characters, hex.
- **IDs.** `create_node.id` is optional and must match `^[A-Za-z0-9_-]{1,64}$`. If absent the app generates `n<counter>`.
  IDs are never reused, including after delete. A batch can refer to ids created earlier in the same batch.
- **Revisions.** `rev` increments on each document edit (also undo, redo, open). `seq` increments on every
  dispatch, including editor-only ones. Both are in every `DispatchOk`.
- **Batches are atomic.** If command *k* fails, nothing is applied and the error carries `index: k`.
- **Origins.** Agent edits are recorded with `origin: {"type":"agent","client":"mcp-<n>"}`. Other values: `ui`,
  `input`, `cli`. (CLI calls through the socket also connect as `mcp-<n>`.)
- **Undo.** One batch is one undo entry, labelled by `label` (default `"Edit"`). Selection, hover, tool, camera and
  expansion state are not in history.

## Tools

### `get_document { depth? }`

Document tree with nested `children`. `depth: 1` returns root nodes only.

```json
{"depth": 1}
```
```json
{"id":"<uuid>","name":"Untitled","version":1,"rev":4,"children":[{"id":"dusk","kind":"frame","name":"Dusk","x":96,"y":80,"width":560,"height":360,"...":"..."}]}
```

### `query_nodes { ids?, kind?, name_contains?, text_contains?, parent?, intersects?, limit? }`

Search in document order. All filters are ANDed. `kind` is `frame | rectangle | ellipse | text`. `intersects` is a world
`{x,y,width,height}`. Returns `{"nodes":[NodeInfo]}`, where `NodeInfo` is the node's fields plus `bounds` (world rect)
and `text_metrics` (null for non-text; `{width, height, lines:[{baseline, height, advance, offset}]}` for text).

```json
{"parent":"card","text_contains":"にち"}
```

### `get_node { id }`

One `NodeInfo`. Unknown id returns an error: `Node not found: <id>`.

### `dispatch { commands, expected_rev?, label? }`

Apply a batch atomically. Returns `DispatchOk {rev, seq, created_ids, changed_ids}`. `expected_rev` rejects the batch
with `stale_revision` if the document revision differs; it applies to any batch. See [Commands](#commands) and
[Errors](#errors).

```json
{
  "expected_rev": 0,
  "label": "Create card",
  "commands": [
    {"type":"create_node","id":"card","node":{"kind":"frame","x":12,"y":16,"width":220,"height":140,"fills":[]}},
    {"type":"create_node","id":"panel","parent":"card","node":{
      "kind":"rectangle","x":10,"y":10,"width":200,"height":120,"corner_radius":[12,12,12,12],
      "fills":[{"type":"linear_gradient","from":[0,0],"to":[1,0],"stops":[
        {"offset":0,"color":"#ff0000ff"},{"offset":1,"color":"#0000ffff"}]}],
      "shadow":{"color":"#00000099","x":0,"y":4,"blur":4,"spread":0}}},
    {"type":"create_node","id":"title","parent":"card","node":{
      "kind":"text","x":30,"y":80,"width":160,"height":30,"content":"こんにちは","font_size":18,
      "fills":[{"type":"solid","color":"#ffffffff"}]}}
  ]
}
```
```json
{"rev":1,"seq":1,"created_ids":["card","panel","title"],"changed_ids":["card","panel","title"]}
```

### `undo`, `redo`

No parameters. Return `DispatchOk`. Fail with a `validation` error (`path: "history"`) when the stack is empty.
Undo and redo apply to the shared history, including edits the user made.

### `get_editor_state`

`{rev, seq, selection, hover, expanded, tool, camera, viewport, gesture, input, cursor, history, meta}`.

- `camera`: `{x, y, zoom}`; `viewport`: `{width, height}` in points (0 until the canvas has laid out).
- `gesture`: `null` or `{origin, label}`.
- `history`: `{can_undo, can_redo, undo_origin, redo_origin, undo_label, redo_label}`.
- `meta`: `{id, name, generation, path, dirty}`.

### `get_changes { since_seq }`

`{seq, resync_required, changes:[{seq, rev, origin, label, changed_ids}]}`. The log is a ring of 4096 entries. When
`since_seq` is older than the ring (or newer than the latest seq), `resync_required` is true and `changes` is empty:
re-read the document. Poll with the last `seq` you saw.

### `hit_test { x, y, space }`

`space` is `view` or `world`. Returns `{"hit": null | {"id": "...", "handle": null | "top_left" | "top" | "top_right" | "right" | "bottom_right" | "bottom" | "bottom_left" | "left"}}`. Same function the mouse uses: handles of the current selection first, then topmost visible, unlocked node.

### `simulate_input { events }`

Run input events through the same tool machine as the mouse and keyboard. Coordinates are view points.
Each event becomes one `input` command in a single batch (atomic, one undo entry for a completed drag).

| `type` | Fields |
|---|---|
| `pointer_down` | `x, y, clicks, modifiers?` |
| `pointer_move` | `x, y, modifiers?` |
| `pointer_up` | `x, y` |
| `pointer_cancel` | none |
| `hover` | `x, y` |
| `wheel` | `x, y, dx, dy, mode` (`points`/`lines`/`pages`), `modifiers?` |
| `pinch` | `x, y, delta, phase` (`start`/`update`/`end`/`cancel`) |
| `key` | `key, down, modifiers?` |

`modifiers` is `{shift, alt, ctrl, meta}`, each defaulting to false. Keys are matched case-insensitively. Bindings:
`v f r o t h` select a tool; `delete`/`backspace` delete the selection; `arrowleft/right/up/down` nudge by 1 pt
(10 with Shift); `escape` cancels a drag; ` ` or `space` held pans.

```json
{"events":[
  {"type":"pointer_down","x":57,"y":61,"clicks":1},
  {"type":"pointer_move","x":97,"y":71},
  {"type":"pointer_up","x":97,"y":71}
]}
```

Prefer `dispatch` for deterministic edits. Use `simulate_input` to test what a user's gesture does.

### `export_png { region, scale, background?, path? }`

Renders on a private offscreen GPU device; editor overlays are not drawn.

- `region`: `{"type":"viewport"}`, `{"type":"node","id":"card","padding":8}` or `{"type":"rect","x":0,"y":0,"width":128,"height":128}` (world).
- `scale`: pixels per point.
- `background`: `[r,g,b,a]` bytes. Default is the workspace colour for `viewport` and transparent for crops.
- `path`: absolute path; the app process writes the PNG there.

Returns `{width, height, rev}` structured content plus an `image/png` content block. Pixel area is capped at 4096².
A `viewport` export waits up to 5 s for the first canvas layout after a cold start.

```json
{"region":{"type":"node","id":"card"},"scale":1,"path":"/tmp/card.png"}
```
```json
{"width":220,"height":140,"rev":3}
```

### `save { path? }`, `open { path }`

`save` writes `.kyan` JSON (temp file, then rename). Without `path` it uses the current file path; a new document
needs one. `open` replaces the document, clears undo and selection. Both return `DispatchOk`.

## Commands

All commands carry `"type"` in snake_case. Unknown fields are rejected.

### Document (undoable)

| Command | Parameters |
|---|---|
| `create_node` | `id?`, `parent?` (a frame; omit for a root), `index?`, `node` (below) |
| `delete_nodes` | `ids` |
| `update_node` | `id`, `patch` (below) |
| `move_nodes` | `ids`, `parent?`, `index?`, `preserve_world` (reparent and reorder) |
| `duplicate_nodes` | `ids` |
| `set_document_name` | `name` |

**`node`** (all fields optional except `kind`): `kind` = `frame` (`children`, `clip_content` default true) |
`rectangle` | `ellipse` | `text`; `name`, `x`, `y`, `width`, `height` (default 100×100, minimum 0.01), `corner_radius`
`[tl,tr,br,bl]` (frames and rectangles only), `opacity` 0..1, `visible`, `locked`, `fills`, `stroke`, `shadow`
(not on text).

Text fields: `content`, `font_family` (default `Inter`), `font_size` (16), `font_weight` (400), `line_height`
(absolute points; omit for the font default), `letter_spacing`, `align` (`left|center|right|justify`),
`sizing` (`fixed|auto_width|auto_height`, default `auto_height`).

**Paint**: `{"type":"solid","color":"#rrggbbaa"}` or
`{"type":"linear_gradient","from":[x,y],"to":[x,y],"stops":[{"offset":0..1,"color":"#rrggbbaa"}, ...]}`.
Gradient endpoints are node-relative 0..1 and must differ; at least 2 stops with non-decreasing offsets.
**Stroke**: `{paint, width, align: inside|center|outside}`. **Shadow**: `{color, x, y, blur, spread, visible?}`.

**`patch`**: any subset of the node fields above, plus `clip_content` (frames) and the text fields (text nodes).
A missing key leaves the value unchanged. `stroke`, `shadow` and `line_height` accept explicit `null` to remove them.
Locked nodes accept only `{"locked": false}`.

```json
{"type":"update_node","id":"panel","patch":{"opacity":0.8,"shadow":null,"fills":[{"type":"solid","color":"#223344ff"}]}}
{"type":"move_nodes","ids":["dot"],"parent":"card","index":0,"preserve_world":true}
```

### Editor state (not undoable)

| Command | Parameters |
|---|---|
| `set_selection` | `ids`, `mode?` (`replace` default, `add`, `toggle`) |
| `set_hover` | `id?` |
| `set_tool` | `tool`: `select frame rectangle ellipse text hand` |
| `set_camera` | `x, y, zoom` (zoom clamped to 0.02..256) |
| `zoom_to_fit` | `ids?` |
| `set_viewport_size` | `width, height` |
| `set_layer_expanded` | `ids, expanded` |

### Gestures

`begin_gesture {label}`, `commit_gesture`, `cancel_gesture`. Document edits made by the gesture's owner while it is
open apply live and collapse into one undo entry on commit. Cancel restores the pre-gesture state. Use this to
preview a long edit; for ordinary edits a single `dispatch` is already one undo entry.

### Input, history, files

`input {event}` (see `simulate_input`), `undo`, `redo`, `new_document`, `open {path}`, `save {path?}`.
`undo`, `redo`, `new_document`, `open` and `save` must be the only command in a batch.

## Errors

A failed `dispatch`, `undo`, `redo`, `simulate_input`, `save` or `open` returns `isError: true` with structured content
`DispatchError`:

```json
{"index": 1, "kind": "not_found", "message": "unknown node missing"}
```

`index` is the position of the failing command in the batch. `kind` is one of:

| `kind` | Meaning |
|---|---|
| `"not_found"` | unknown node id |
| `"locked"` | node or an ancestor is locked |
| `"invalid_parent"` | parent is not a frame, or is inside the moved subtree |
| `"duplicate_id"` | id is in use or retired |
| `{"validation":{"path":"opacity"}}` | invalid value; `path` names the field |
| `"stale_revision"` | `expected_rev` differs from the current revision |
| `{"busy":{"gesture_label":"Inspector"}}` | another origin owns an open gesture |
| `"io"` | file open/save failure |
| `"not_implemented"` | reserved |

**Busy.** While a gesture is open (the user dragging, an inspector slider, or an agent `begin_gesture`), any
document edit from another origin fails with `busy` and changes nothing. Editor-only commands (selection, camera,
tool, ...) and reads are always allowed. Retry after a short delay.

Other failures (`get_node` not found, export errors, a lost task) return an error with a plain text or
`{"message": "..."}` body.

## Known limitations

These come from the M0 code review (`/tmp/kyanbasu-council/m0-review.md`, source reading plus a scratch probe
crate). They are open at the time of writing.

- **Gesture ownership is not recoverable by the user.** If an agent starts a gesture (`begin_gesture`, or `pointer_down`
  via `simulate_input`) and then stops calling, the user's Escape, undo and inspector edits can fail with `busy`
  until that MCP connection closes. Finish or `cancel_gesture` what you start, in the same connection.
- **Error structure and strict MCP clients.** Error results carry `structuredContent` alongside `isError`, and the
  tools declare an `outputSchema` for the success shape. A client that validates `structuredContent` before checking
  `isError` (reviewed: TypeScript `@modelcontextprotocol/sdk` 1.26–1.30) can report a schema mismatch and drop the
  `index` and `kind`. Not run against such a client. Claude Code's behaviour was not tested either; read
  `get_editor_state` and `get_changes` if an error body looks empty.
- **A lost `pointer_up` leaves a drag open**, which blocks the next `pointer_down` until `escape` or `pointer_cancel`.
- **No-op dispatches** (for example repeated `hover` with an unchanged target) still advance `seq` and fill the
  change log; many of them push `since_seq` pollers into `resync_required`.
- **Inspector edits by the user are not revision-checked.** A user edit made at the same moment as an agent edit can
  overwrite the agent's value for the properties it touches.
