# Kyanbasu agent API

The running app serves 25 MCP tools. Every tool calls `kyanbasu_core::Session`, the same
object the toolbar, layers panel, inspector and canvas input use. An agent therefore sees and edits
the document the user is looking at. Sources: `crates/kyanbasu-agent/src/{batch,tools}.rs`,
`crates/kyanbasu-core/src/{clipboard,command,components,constraints,document_index,image,inline,layout,model,pages,rich,session,snap,snapshot,svg,text,v7,variables,variants}`, `crates/kyanbasu-render/src/svg.rs`. The tool list and the example flows below are
exercised by `crates/kyanbasu-agent/tests/e2e.rs`.

## Connect

The app listens on a Unix socket: `~/Library/Application Support/dev.kyanbasu.app/agent.sock`
(directory 0700, socket 0600, same-UID peers only). Override the path with `KYANBASU_AGENT_SOCKET` in both
the app and the client. Use a private directory; the app refuses a shared one such as `/tmp`.

MCP clients speak stdio. The app binary doubles as a bridge: `Kyanbasu --mcp` copies stdin/stdout to the
socket and starts the app with `open -b dev.kyanbasu.app` if the socket is missing (15 s timeout).
Set `KYANBASU_NO_LAUNCH=1` to fail immediately if the socket is unavailable. The in-app ACP
bridge uses this setting and a private socket for each panel session.

Executable paths:

| Build | Path |
|---|---|
| `shipit ship --platform macos --channel development --install` | `<repo>/target/shipit/macos-dev/Kyanbasu.app/Contents/MacOS/Kyanbasu` |
| Installed app | `/Applications/Kyanbasu.app/Contents/MacOS/Kyanbasu` (path assumed from the standard install location; not checked on this machine) |

### In-app Agent panel

Kyanbasu is the ACP client. Select Claude (default) or Codex in **Agent** and send a message.
The Rust acp-universe SDK starts the signed-in CLI on demand. Kyanbasu searches PATH and then
the user's interactive login shell for an absolute executable path.

| Agent | CLI | Permissions |
|---|---|---|
| Claude (default) | `claude -p` with stream JSON | Manual approval over stdio, built-in tools disabled, strict MCP config, user settings |
| Codex | `codex app-server` | Read-only sandbox, user review on request, one thread and direct tools (no CLI version pin) |

For each ACP session the app supplies an MCP server named **`kyanbasu_panel`** running its own
`Kyanbasu --mcp` on the private socket. Use that server for canvas work, even if another Kyanbasu
server is configured. Both agents restrict MCP to this private server. Codex disables inherited
servers, apps and plugins for the session. A global server named `kyanbasu_panel` conflicts with
the private identity and prevents Codex startup. No global MCP registration is needed.

Switching agents tears down the old session and clears its transcript. Both CLIs keep their configured models. A startup or prompt failure
returns control and displays an error without switching models. Codex sessions start only if the
CLI confirms on-request approval, the user as reviewer and a read-only sandbox, and the SDK
verifies the session configuration, direct model catalog, effective thread features and private MCP inventory.
The SDK uses a temporary catalog for this process. The transcript shows private MCP tools,
MCP resource requests and file edits. Delegation, code-mode `exec` and `wait`, shell commands,
web search, image tools, clocks and asynchronous question/message tools are unavailable.
An event or request for another thread ends the session with an error. The SDK interrupts
the foreign thread without answering its requests. The next Send opens a new session.

A shell request can produce a refusal without a permission prompt. Codex may still request a
file edit through `apply_patch`. The panel only sees requests the CLI forwards.

Automatic `allow_once` requires the active session and `toolCall._meta.acpUniverse.mcpServer.name`
equal to `kyanbasu_panel`. Claude must report source `dynamic` and an exact `mcp__kyanbasu_panel__`
name with a registered tool suffix. Codex must report source `codex_mcp_elicitation` and
`codexApprovalKind` equal to `mcp_tool_call`. Other requests, including shell commands, file changes, other servers and
unrecognized requests, go to the panel for a one-time decision. For Codex requests for additional
permissions (`item/permissions/requestApproval`), **Allow once** grants those permissions for the
rest of the turn. If there are no one-time options, the only choice is Deny. Stop cancels pending requests.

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

On success, `--cli call` prints the MCP tool result as JSON. On tool failure, both CLI commands print
the [error envelope](#errors) directly to stderr and exit with status 1.

```sh
app=/Applications/Kyanbasu.app/Contents/MacOS/Kyanbasu
"$app" --cli call get_document '{"depth":1}'
"$app" --cli call dispatch '{"commands":[{"type":"set_tool","tool":"rectangle"}]}'
"$app" --cli snapshot view.png     # export_png, viewport, scale 1; prints {width,height,rev}
```

Each CLI invocation opens a fresh connection. On `not_in_control`, the CLI calls `begin_work` on that
connection and retries the original request once if granted. This also applies to `snapshot`, which writes
a PNG. A write can therefore take control from an idle user. Stop affects only that invocation. Disconnect
releases control and cancels unfinished gestures, so send the entire gesture in one batch.

## Exclusive control

The user starts in control. External MCP clients call `begin_work` before writing and `end_work` when
finished, on the same connection. Only one agent can hold control. All dispatches require control,
including selection and camera changes, simulated input, undo, redo, image and SVG imports, file operations, batch exports, and PNG or SVG exports
to a path. Reads and inline PNG or SVG exports remain available to everyone.

While an agent works, the user can inspect nodes, expand layers, hover, click to select (Shift toggles),
toggle view options, and pan or zoom with wheel or pinch. The user can save between gestures. **Selection, camera, view options and hover
are shared.** A user click can change the targets of Delete and arrow keys, and zooming can change what
`simulate_input` hits. Prefer `dispatch` with explicit node IDs and world geometry, converting positions to
parent-local coordinates where required. Viewer events never drive the agent's drag. A change of
controller clears held keys, including Space.

**Stop** immediately returns control to the user and rolls back any open agent gesture. Committed edits
remain undoable. After `stopped_by_user`, stop working and wait for the user's instruction. An external
agent may call `begin_work` again only after the user asks it to continue. Writes keep failing until
control is granted again. If the first attempt after Stop is `begin_work`, it reports the stop once too.

**In-app ACP sessions** share one identity across their private socket connections. Startup leaves the
user in control. Each prompt takes control just before it starts and releases it on any turn end or
failure. Stop revokes control immediately and sends ACP `session/cancel`. Send stays disabled until
the reply arrives or the session is torn down (10 s cancellation timeout). A normal turn end racing
Stop also preserves the conversation. Send another message to resume. If the panel reports lost
context, the next message starts a fresh session.

On `kyanbasu_panel`, every `export_batch` call returns `user_only` before filesystem access.
On this server, `save`, `open`, `export_png`, `export_svg`, `import_svg` or `import_image` with a path and any `dispatch` batch containing
`save`, `open` or `new_document` fail with `error.kind = "user_only"`. Ask the user to perform the
action. Inline SVG exchange, PNG export and base64 `import_image` data remain available.

## Conventions

- **Units.** Points, y down. Node `x`/`y` are relative to the parent frame. `bounds` in query results are world
  coordinates. Camera and `space: "view"` are view points. `rotation` is clockwise degrees around the node box
  centre and is normalised to `(-180, 180]`. A node's `world_transform` is `[a,b,c,d,e,f]`, mapping local
  `(u,v)` to world `(a*u+c*v+e, b*u+d*v+f)`. For example, a 100×40 node at `(10,20)` with rotation 90 has
  world corners `(80,-10),(80,90),(40,90),(40,-10)` and transform `[0,1,-1,0,80,-10]`.
- **Colours.** `#rrggbbaa`, nine characters, hex.
- **IDs.** `create_node.id` is optional and must match `^[A-Za-z0-9_-]{1,64}$`. If absent the app generates `n<counter>`.
  IDs are never reused, including after delete. A batch can refer to ids created earlier in the same batch.
- **Revisions.** `rev` advances on document changes (including undo, redo and open). `seq` advances on
  each published change, including editor-only changes. If document, editor state, metadata and history
  are unchanged, `DispatchOk` returns the current `rev` and `seq` without a publication or log entry.
  Examples include hovering the same target repeatedly and setting the current tool again.
- **Batches are atomic.** If command *k* fails, the batch is rolled back and the error carries `index: k`.
- **Origins.** External MCP and CLI edits use `{"type":"agent","client":"mcp-<n>"}`. Panel sessions use
  `acp-<n>` as the client ID. User origins are `ui` and `input`.
- **Undo.** One batch is one undo entry, labelled by `label` (default `"Edit"`). Selection, hover, tool, camera, view options and
  expansion state are not in history.

## Tools

### `begin_work {}`, `end_work {}`

Both return the current controller, either `{"type":"user"}` or an agent such as
`{"type":"agent","id":"mcp-1","name":"example","kind":"external"}`. The external name comes from
MCP client info. Acquiring twice as the owner is harmless. Releasing as a non-owner changes nothing.
Control transitions advance `seq` and appear in `get_changes`.

For a panel agent (`kind: "acp"`), `begin_work` only checks whether the current turn holds control.
Outside a turn it returns `not_in_control`. Neither `end_work` nor disconnecting a single bridge ends
the turn. Closing the panel session releases control and closes all its bridges.

### `list_pages {}`

Returns `{active_page, pages: [{id, name, background, guides, mode_overrides, root_count, node_count}]}` in page order.
Page and node IDs share one namespace. Reads on other pages leave the active page and its camera unchanged.

### `get_component_set {id}`

Read a set frame without taking control. Returns `{description, variant_axes, default_variant, properties}`.
Read its child IDs with `get_node`. Each child is a main frame with a unique, complete
`component.variant_values` tuple. Instances reference a child main directly.

| Dispatch command | Fields and behavior |
|---|---|
| `create_component_set` | `ids` of at least two unlocked mains, `id?`, `name?`, `description?`, `axes?: [{name,values}]`. Creates an Auto Layout frame. The first ID is the default. |
| `update_component_set` | `id`, `description?`, `variant_axes?`, `default_variant?`. Change child tuples in the same batch when editing axes. |
| `delete_component_set` | `id`. As with `delete_nodes`, surviving instances of any child block deletion at `component`. |
| `define_component_property` | `component` (set or main ID), `id?`, `prop`. Generated property IDs appear in `created_ids`. |
| `remove_component_property` | `component`, `prop_id`. Also clears bindings and assigned values for this definition. |
| `set_instance_property` | `id`, `prop_id`, `value`. Use `{"boolean":false}`, `{"text":"Save"}` or `{"instance_swap":"iconMain"}`. |
| `reset_instance_properties` | `id`, `prop_ids?`. Omit the list to reset all exposed values to their defaults. |
| `set_instance_variant` | `id`, `values` (axis name to value, omitted axes retain their values), `on_unmapped?: "drop" \| "reject"`. |

Use `update_node.patch.variant_values` to set explicit tuples on mains. Otherwise names such
as `Size=Small, State=On` supply the tuple. Plain names use the supplied axes in input order
(last axis varies fastest), or a single inferred `Variant` axis using unique names or IDs.

A property definition has `type`, `name` and `default`. Types are `boolean`, `text` and
`instance_swap` (a main ID with optional `preferred` main IDs). Bind main descendants through
`node.prop_bindings` or replace that map via `update_node.patch`. Keys are `visible`,
`text_content` and `instance_component` respectively. A field has one writer. On copies,
direct `update_node` or `edit_text` writes to an exposed field fail at `instance`. Use
`set_instance_property` on the owning instance. The same field cannot also bind a variable.
Cycles and component dependency depths above 48 fail at `component`.

Shared property values follow their IDs. Local override transfer first matches property
bindings, then explicit `slot_id` (also patchable, null clears), then an unambiguous
(name, kind) pair. Default `drop` returns diagnostics in `DispatchOk.warnings` for unmapped
keys. With `reject`, any loss fails the entire batch at `overrides`.

```json
{"commands":[
  {"type":"create_node","id":"off","node":{"kind":"frame","name":"State=Off"}},
  {"type":"create_node","id":"on","node":{"kind":"frame","name":"State=On"}},
  {"type":"create_component","ids":["off"]},
  {"type":"create_component","ids":["on"]},
  {"type":"create_component_set","id":"toggle","ids":["off","on"]},
  {"type":"define_component_property","component":"toggle","id":"show","prop":{"type":"boolean","name":"Show","default":true}},
  {"type":"create_node","parent":"on","node":{"kind":"ellipse","prop_bindings":{"visible":"show"}}},
  {"type":"create_instance","id":"control","component":"off","x":0,"y":0},
  {"type":"set_instance_variant","id":"control","values":{"State":"On"}},
  {"type":"set_instance_property","id":"control","prop_id":"show","value":{"boolean":false}}
]}
```

### `get_variables {}`

Returns the document's `{collections, variables}` without taking control. Collections and their
modes are ordered arrays. The `variables` object maps IDs to authored definitions, including
aliases. Read `get_node` for a node's `bindings`, local `mode_overrides` and resolved properties.

Use one `dispatch` batch to create a collection, define a number, choose a mode on an existing
page and bind a node on that page. This example sets the node's opacity to 0.5.

```json
{"commands":[
  {"type":"create_variable_collection","collection":{"id":"theme","name":"Theme",
    "modes":[{"id":"light","name":"Light"},{"id":"dark","name":"Dark"}],"default_mode":"light"}},
  {"type":"upsert_variable","variable":{"id":"alpha","name":"Opacity","collection":"theme",
    "kind":"number","values":{"light":{"number":1},"dark":{"number":0.5}}}},
  {"type":"set_mode_override","target":{"page":"other"},"collection":"theme","mode":"dark"},
  {"type":"bind_variable","ids":["remote"],"target":"opacity","variable":"alpha"}
]}
```

- `update_variable_collection` takes the same `collection` object as creation. Provide at least
  one mode and choose its default from that list. Added modes copy the old default value.
  Clear overrides of removed modes in the same batch.
- Each variable has one `kind` and a `values` entry for every mode ID. Use `{"color":"#223344ff"}`,
  `{"number":12}`, `{"string":"Hello"}`, `{"boolean":true}` or `{"alias":"other_id"}` for a
  variable of the same kind. Alias cycles and chains over 16 hops fail validation.
- For frame or instance scope use `"target":{"node":"frame_id"}` in `set_mode_override`.
  Omit `mode` to clear the override. The closest override wins, followed by the page and then
  the collection default.
- Color targets for solid fills, solid strokes and shadows are `fill_color:0`, `stroke_color` and `effect_color:effect_id`. Number targets
  are `width`, `height`, `min_width`, `max_width`, `min_height`, `max_height`, `corner_radius:0`,
  `opacity`, `stroke_width`, `font_size`, `line_height`, `letter_spacing`, `layout_gap`,
  `layout_counter_gap` and `layout_padding:0`. Replace the sample indices with zero-based
  positions. Bind a boolean to `visible` or a string to `text_content` on text with no spans.
  Unbind `text_content` before adding spans with `format_text`.
- `unbind_variable` takes `ids` and `target`. Direct property edits remove the affected
  binding. `delete_variable` and `delete_variable_collection` each take an `id` and detach
  affected bindings, preserving resolved values. This includes indirect consumers through
  aliases. Surviving aliases that pointed at a deleted token become literals in each mode,
  using collection defaults for other collections. Undo restores the definitions and links.

### `get_document { depth?, page? }`

Document tree with nested `children` for the requested page (default active), plus the same page list and live `active_page` as `list_pages`. `depth: 1` returns root nodes only.

```json
{"depth": 1}
```
```json
{"id":"<uuid>","name":"Untitled","version":9,"rev":4,"active_page":"p1","pages":[{"id":"p1","name":"Page 1","background":null,"guides":[],"mode_overrides":{},"root_count":1,"node_count":1}],"children":[{"id":"dusk","kind":"frame","name":"Dusk","x":96,"y":80,"width":560,"height":360,"rotation":0,"...":"..."}]}
```

### `query_snap { page?, ids, delta, handle?, zoom? }`

Preview a move of `ids` by a world-space `delta` of `{x,y}`. Supply a resize handle
(e.g. `right` or `bottom_right`) to preview a resize. The page defaults to the active
page. Use a positive `zoom` to override the page camera zoom for the 5-point attachment tolerance.
This read requires no control and leaves the document, active page and selection unchanged.

Returns `{delta, guides, spacing}` with the adjusted delta, an array of world-space
line segments `[{x,y},{x,y}]`, and equal-gap hints `{at:{x,y},distance}`.
Persistent `page.guides` snap only when both `show_rulers` (default `false`) and `snapping` (default `true`) are enabled; frame `layout_grids` snap when both `show_layout_grids` and `snap_grids` (both default `true`) are enabled.
With `smart_guides` off, both hint arrays are empty. Interactive drags release at 8 points. Hold Command during a drag to bypass snapping.
Auto Layout flow reorder takes priority.

```json
{"page":"other","ids":["remote"],"delta":{"x":76,"y":0},"zoom":1}
```

### `query_nodes { page?, ids?, kind?, name_contains?, text_contains?, parent?, intersects?, limit? }`

Search the active page by default, one named page by ID, or all pages in document order with `"page":"*"`. The limit applies across pages. All filters are ANDed. `kind` is `frame | instance | group | rectangle | ellipse | path | text`. `intersects` is a world
`{x,y,width,height}`. Returns `{"nodes":[NodeInfo]}`, where `NodeInfo` is the node's fields plus `bounds` (world rect)
and `text_metrics` (null for non-text; `{width, height, lines:[{baseline, height, advance, offset}]}` for text). It also
contains `world_transform`, `world_rotation`, and `corners` in clockwise TL, TR, BR, BL order.

```json
{"parent":"card","text_contains":"にち"}
```

### `get_node { id }`

Node IDs resolve across the document. Both `get_node` and `query_nodes` include `page_id` in each result. Geometry uses the owning page.

One `NodeInfo`. An unknown ID returns a `not_found` error. Both read tools return groups as
`kind:"group"` with `children` in paint order. Use the derived world `bounds` for geometry.
The stored group box can lag child edits until the batch or gesture commits.

### `copy_nodes { ids }`

Read-only. Returns `{ fragment }` without accessing the OS clipboard or requiring control.
The string starts with `KYAN/1 ` followed by JSON containing `format: "kyanbasu.fragment"`,
`version: 1`, `source_doc`, world-space `origin`, painter-ordered `roots`, flat `nodes` and
an `images` map from SHA-256 identifiers to base64 PNG/JPEG bytes. Selected descendants
of another selected node appear only once. Copying a materialized nested `instance`
without its outer owning `instance` (directly or inside a copied container, including an `instance_swap` slot) re-roots its
descendants' `source` links to its own component subtree and merges ancestor instance
overrides, slot placement, bindings and `mode_overrides` onto the copied instance so pasted copies keep all overrides and stay live.
The full UTF-8 string is limited to 8 MiB and the fragment to 10,000 nodes. Pass the
string unchanged to `paste_nodes`.

### `dispatch { commands, expected_rev?, label? }`

Apply a batch atomically. Returns `DispatchOk {rev, seq, created_ids, changed_ids, detached_count, warnings?}`. `expected_rev` rejects the batch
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
      "effects":[{"id":"shade","kind":"drop_shadow","visible":true,"shadow":{"color":"#00000099","x":0,"y":4,"blur":4,"spread":0}}]}},
    {"type":"create_node","id":"title","parent":"card","node":{
      "kind":"text","x":30,"y":80,"width":160,"height":30,"content":"こんにちは","font_size":18,
      "fills":[{"type":"solid","color":"#ffffffff"}]}}
  ]
}
```
```json
{"rev":1,"seq":2,"created_ids":["card","panel","title"],"changed_ids":["card","panel","title"]}
```

### `undo`, `redo`

No parameters. Return `DispatchOk`. Fail with a `validation` error (`path: "history"`) when the stack is empty.
Undo and redo apply to the shared history, including edits the user made. They switch to the affected page when it exists. Page views are session-only. Files saved in v9 store ordered pages with nested children and open on the first page. Versions 1–5 migrate to one page named Page 1. Version 6 retains its pages. The v7 migration adds empty page `guides` and frame `layout_grids`, clears both flip flags, and sets both constraints to `start`. Background blur, shadow and layer blur migrate in that order with IDs `legacy_bg_blur`, `legacy_shadow` and `legacy_layer_blur`. Instance overrides of any of these fields become one `effects` override. The v8 migration initializes empty `export_presets` on every node and empty `spans` plus `italic: false`, `underline: false` and `strikethrough: false` on text nodes. The v9 migration starts with empty variable collections, bindings, mode overrides, component sets, variant tuples and property bindings/values. Newer files are rejected.

### `get_editor_state`

`{rev, seq, active_page, control, selection, hover, expanded, tool, camera, viewport, view_options, gesture, text_edit, input, cursor, history, meta}`.

- `view_options` contains the five booleans listed under `set_view_options`.
- `camera`: `{x, y, zoom}`; `viewport`: `{width, height}` in points (0 until the canvas has laid out).
- `text_edit` is `null` or `{node, origin, anchor, caret, composition, created_empty, pending}`.
- `gesture`: `null` or `{origin, label}`.
- `history`: `{can_undo, can_redo, undo_origin, redo_origin, undo_label, redo_label}`.
- `meta`: `{id, name, generation, path, dirty}`.

### `get_changes { since_seq }`

`{seq, resync_required, changes:[{seq, rev, origin, label, changed_ids}]}`. The log is a ring of 4096 entries. When
`since_seq` predates the last evicted entry or exceeds the latest published `seq`, `resync_required` is true
and `changes` is empty. Re-read the document in that case.

A change of hover target still advances `seq` and updates the canvas. Batches containing only `hover`,
`set_hover` or `pointer_move` without a drag do not occupy ring entries. Poll with the response's top-level
`seq` even if `changes` is empty. Gaps alone do not require resync. Read `get_editor_state` for current hover.

### `hit_test { x, y, space, deep? }`

`space` is `view` or `world`. Returns `{"hit": null | {"id": "...", "handle": null | "rotate" | "top_left" | "top" | "top_right" | "right" | "bottom_right" | "bottom" | "bottom_left" | "left"}}`. Same function the mouse uses: resize handles win first, then the four rotate corner zones, then the topmost visible, unlocked node. Rotate zones are quarter-annuli 4–16 view pixels outside the oriented selection corners.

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
`v f r o p t h` select a tool (`r` requires `shift: false` so `Shift+R` ruler toggles keep the active tool); `enter`/`return` finishes an open Pen path; `delete`/`backspace` deletes the selected
anchor in path point-edit mode or deletes the node selection otherwise; `arrowleft/right/up/down` nudge by 1 pt
(10 with Shift); `shift+h` and `shift+v` flip the selection horizontally or vertically; `cmd+a` selects unlocked visible siblings (or roots); `alt+a/h/d/w/v/s` aligns and `alt+shift+h/v`
distributes; `meta` (`Cmd`) held during a move or resize drag bypasses snapping and classic constraints; during an active inline `text_edit` with a non-empty selection and no active IME composition, `cmd+b`, `cmd+i` and `cmd+u` toggle bold (`700`/`400`), italic and underline on the selected range (`format_text`), and same-node pointer presses/drags (1/2/3 clicks, `shift` extend) place or extend the text selection; `escape` cancels an open gesture or inline text edit, or exits point editing and Pen; ` ` or `space` held pans.
`pointer_cancel` cancels an open drag, pan or marquee gesture and drops an in-flight Pen press while keeping placed Pen anchors and path point-edit mode.

```json
{"events":[
  {"type":"pointer_down","x":57,"y":61,"clicks":1},
  {"type":"pointer_move","x":97,"y":71},
  {"type":"pointer_up","x":97,"y":71}
]}
```

For a selected card, a rotate drag starts in the top-left corner zone and can use Shift for 15° snapping.

```json
{"events":[
  {"type":"pointer_down","x":42,"y":38,"clicks":1},
  {"type":"pointer_move","x":116,"y":14,"modifiers":{"shift":true}},
  {"type":"pointer_up","x":116,"y":14}
]}
```

Prefer `dispatch` for deterministic edits. Use `simulate_input` to test what a user's gesture does.

### `import_svg { data?, path?, name?, parent?, page?, x?, y?, policy? }`

Call `begin_work` first. Supply exactly one of raw UTF-8 SVG XML in `data` or a local
`path` on the app host. The optional `name` labels the imported frame. Its world
bounding box starts at `x`, `y` (both default to zero). A parent implies its page.
Parsing runs on a worker. The editor rechecks control, active page and document
identity before inserting the entire tree as one undoable edit. The result is
`{ node_id, rev, warnings }`, where `node_id` identifies the root frame.

The importer preserves groups, basic geometry, paths, rich text, local gradients,
local uses and single rectangular, rounded rectangular or circular clips.
Nonuniform and skewed shape transforms become paths. Text under those transforms
is approximate. `policy` defaults to `"skip_unsupported"`. Use `"strict"` to fail on
unsupported elements or missing use targets. Check `warnings` (each has `element`
and `message`) for omitted elements, unsupported styles, filters, masks, image
patterns or clip geometry. Kyanbasu exports carry editable effect and stroke
metadata alongside standard SVG.

Both policies reject DTDs, entity declarations, scripts, event attributes,
foreign objects and external references, including in definitions. Limits are
8 MiB, 50,000 XML nodes, depth 48 and 16 nested local uses. Reference expansion
also has node and byte budgets. Cycles fail validation. Panel clients supplying
`path` get `user_only` before file access, even if they also supply `data`.

```sh
Kyanbasu --cli call import_svg '{"path":"/Users/me/icon.svg","name":"Icon","x":24,"y":16}'
Kyanbasu --cli call import_svg '{"data":"<svg width=\"24\" height=\"24\"><circle cx=\"12\" cy=\"12\" r=\"10\"/></svg>"}'
```

### `export_svg { page?, region?, outline_text?, path? }`

Read a single snapshot. Omit `page` for the active page and `region` for all
visible page content. The optional region uses the same tagged `node` (with
optional padding), `rect` or `viewport` form as `export_png`. A node export includes
its subtree. The result is `{ svg, width, height, rev, warnings }` with dimensions
in document points. Semantic text and styled spans are the default. Set
`outline_text: true` for positioned glyph paths and inline PNG color emoji.
Check `warnings` for font, soft wrap, paint and viewer-dependent backdrop blur
limitations. Images are embedded directly in the XML.

Inline export is available to viewers. An external controller may supply
`path` after `begin_work` to atomically replace a local file and still receive the
XML. A panel path returns `user_only` before file access.

```sh
Kyanbasu --cli call export_svg '{"page":"p1"}'
Kyanbasu --cli call export_svg '{"region":{"type":"node","id":"card","padding":8},"outline_text":true,"path":"/Users/me/card.svg"}'
```

### `import_image { data?, path?, name?, parent?, page?, x?, y? }`

Call `begin_work` first. Supply exactly one of standard base64 `data` (without a data URL prefix)
or a local `path` on the app host. Use absolute paths with the CLI. Panel agents can send data.
A panel path returns `user_only` before any file access, even when data is also present.

```sh
Kyanbasu --cli call import_image '{"path":"/Users/me/photo.jpg","name":"Photo","x":24,"y":16}'
```

The result is `{image, width, height, node_id}`. Import creates one undoable rectangle with
one point per pixel and a single image fill. Coordinates default to (0, 0) relative to the
parent or page root. Each v9 `.kyan` JSON file embeds only the original PNG or JPEG bytes
referenced by the saved document as base64 in an `images` table keyed by `sha256:<hex>`.
Repeated paints share the same entry, while deleted images remain in memory only while
undo/redo or an active edit references them. Opening the document needs no access to the
original paths. Older v1–v5 files migrate on open.

Validation paths include `image` for neither or both sources (or an unknown/malformed hash),
`image.format` for unsupported formats, `image.size` above 32 MiB of file bytes, `image.data`
for bad base64 or corrupt or indexed PNG data, and
`image.dimensions` for PNG or JPEG header dimensions or decoded dimensions outside 1–8192 pixels per side. File read
errors return `io`. Control errors follow the same rules as `dispatch`.

To reuse the image, substitute the returned hash and node ID in this subsequent `dispatch` batch.

```json
{"commands":[
  {"type":"update_node","id":"<node_id>","patch":{"effects":[{"id":"soft","kind":"layer_blur","blur":{"radius":4}}]}},
  {"type":"create_node","node":{"kind":"rectangle","x":320,"width":240,"height":180,
    "fills":[{"type":"image","image":"sha256:<hex>","scale_mode":"fit","opacity":1}],
    "effects":[{"id":"glass","kind":"background_blur","blur":{"radius":8}}],"opacity":0.8}}
]}
```

### `export_batch { jobs: [{ page?, id, preset_ids? }], directory }`

External controllers only. Call `begin_work` first. All jobs use one snapshot revision.
An omitted page means the active page. Omit `preset_ids` to export every preset in
node order, or list IDs in the desired order. Supply an existing absolute folder.
Each filename combines the sanitized node name (fallback node ID), suffix and
format extension. Use distinct suffixes for multiple scales of the same format.
Case-insensitive collisions within the batch or with existing directory entries fail before any files are staged.
Rendering and staging finish before publication. Each file is renamed atomically.
A filesystem failure during publication can leave earlier renames in place.
The result is `{ rev, files: [{ path, format, width, height }], warnings }`.
PNG dimensions are pixels. SVG scales the outer dimensions and keeps its viewBox.

Use `dispatch` with `set_export_presets` to replace the node's `export_presets`
or pass an empty list to clear it. The whole list is one undoable instance
override. Each preset requires `id`, `format` (`png` or `svg`), `scale` and
`suffix`. SVG defaults to semantic text. Set `outline_text: true` for outlines.

```json
{"commands":[{"type":"set_export_presets","id":"card","presets":[
  {"id":"retina","format":"png","scale":2,"suffix":"@2x"},
  {"id":"vector","format":"svg","scale":1,"suffix":""}
]}]}
```
```sh
Kyanbasu --cli call export_batch '{"jobs":[{"id":"card"}],"directory":"/Users/me/Exports"}'
```

### `get_text_runs { id }`

Returns `{ id, rev, content, runs }` with effective styles including base-style
gaps. Use `format_text` in dispatch to overlay a nonempty style on a half-open
Unicode scalar range whose endpoints are grapheme boundaries, or pass `start == end`
at the collapsed caret of an active `text_edit` on `id` to set `text_edit.pending`
for subsequent insertions. Stored `spans` are ordered `{ start, end, style }`
entries (at most 4096). Styles accept font attributes, `italic`, `underline`,
`strikethrough`, spacing, line height and color.

### `export_png { region, scale, page?, background?, path? }`

The default target is the active page. Pass the owning `page` for a node on another page. Viewport exports use the target page camera and background unless overridden. Crops retain their transparent default.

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
| `create_variable_collection` | `collection: {id, name, modes: [{id, name}], default_mode}` |
| `update_variable_collection` | `collection: {id, name, modes, default_mode}` |
| `delete_variable_collection` | `id`. Detaches affected bindings and clears mode overrides, preserving resolved values. |
| `upsert_variable` | `variable: {id, name, collection, kind, values}` |
| `delete_variable` | `id`. Detaches direct and transitive alias bindings, preserving resolved values. |
| `set_mode_override` | `target` (`{"page": id}` or `{"node": id}`), `collection`, `mode?` (omit or null to clear) |
| `bind_variable` | `ids`, `target`, `variable` |
| `unbind_variable` | `ids`, `target` |
| `create_page` | `id?`, `name?`, `index?` (default end), `background?`. Returns the page ID in `created_ids`. Switch explicitly. |
| `rename_page` | `id`, `name` (1–128 characters after trimming) |
| `reorder_page` | `id`, `index` (zero-based after removal) |
| `duplicate_page` | `id`, `new_id?`, `name?`. Inserts after source. Returns the page ID first, then cloned node IDs. Internal main links follow their clones. External links stay live. |
| `delete_page` | `id`. Retires page and node IDs. Rejects the last page (`page`) and mains used on surviving pages (`component`). Deleting the active page selects its next neighbor, or the previous one at the end. |
| `set_page_guides` | Page `id`, complete `guides` array. Each entry has a unique `id`, `axis` (`horizontal` or `vertical`) and finite world `position` (y or x respectively). |
| `set_layout_grids` | Frame `id`, complete `grids` array (see below). |
| `set_page_background` | `id`, `color?` as `#rrggbbaa`. Omit or pass null to restore `#f5f5f5ff`. |
| `create_node` | `id?`, `page?`, `parent?` (frame or group, omit for a root), `index?`, `node` (below) |
| `delete_nodes` | `ids` |
| `set_export_presets` | `id`, `presets` (complete ordered array) |
| `set_effects` | `id`, `effects` (complete ordered array) |
| `update_node` | `id`, `patch` (below), `ignore_constraints?` (default false) |
| `flip_nodes` | `ids`, `axis` (`horizontal` or `vertical`) |
| `set_constraints` | `ids`, `horizontal`, `vertical` (each `start`, `end`, `both`, `center` or `scale`) |
| `edit_paint` | `id`, `edit` (one operation below) |
| `move_nodes` | `ids`, `parent?`, `page?`, `index?`, `preserve_world?` (default true) (reparent and reorder, preserving rotated world geometry) |
| `rotate_nodes` | `ids`, `by`, `pivot?` (clockwise degrees in y-down space; default is the union world AABB centre) |
| `format_text` | `id`, `start`, `end`, `style` |
| `edit_text` | `id`, `start`, `end`, `text` |
| `begin_text_edit` | `id`, optional `created_empty` (default false) |
| `end_text_edit` | `commit` boolean |
| `edit_path` | `id`, `ops` (see below) |
| `boolean_nodes` | `ids`, `op`, `id?`, `name?` |
| `flatten_nodes` | `ids` (rectangles and ellipses) |
| `group_nodes` | `ids`, `id?`, `name?` |
| `ungroup_nodes` | `ids` (groups only) |
| `align_nodes` | `ids`, `align`, `to?` (`selection` or `parent`) |
| `distribute_nodes` | `ids`, `axis` (`horizontal` or `vertical`), `spacing?` |
| `create_component` | `ids`, `id?`, `name?`, `description?` |
| `create_component_set` | `ids` (`>= 2` unlocked mains), `id?`, `name?`, `description?`, `axes?: [{name, values}]` |
| `update_component_set` | `id`, `description?`, `variant_axes?`, `default_variant?` |
| `delete_component_set` | `id` (guarded by live instances of any child main at `component`) |
| `define_component_property` | `component` (set or main ID), `id?`, `prop` |
| `remove_component_property` | `component`, `prop_id` |
| `set_instance_variant` | `id`, `values`, `on_unmapped?: "drop" \| "reject"` |
| `set_instance_property` | `id`, `prop_id`, `value` |
| `reset_instance_properties` | `id`, `prop_ids?` |
| `create_instance` | `component`, `page?`, `parent?`, `index?`, `x`, `y`, `id?`, `name?` |
| `detach_instance` | `ids` of instance roots |
| `reset_overrides` | `ids` of instances or descendants, `fields?` |
| `paste_nodes` | `fragment`, `page?`, `parent?`, `at?`, `offset?` (below) |
| `duplicate_nodes` | `ids` |
| `bring_to_front`, `bring_forward`, `send_backward`, `send_to_back` | Required nonempty `ids`. Reorder top-level targets within each parent or page in paint order, preserving relative order. Forward/backward move each selected run by one unselected sibling. Front/back move to the end/start. Locked targets or ancestors reject the batch. Requires control and supports undo. |
| `set_document_name` | `name` |

For `create_node`, `create_instance`, `move_nodes`, `paste_nodes`, `import_svg` and `import_image`, an omitted `parent` targets the specified `page` or the active page. A `parent` implies its own page; an explicit conflicting `page` fails validation at `page`. Instance links stay live across pages. Use `dispatch` for page commands, including from `--cli call dispatch`.

**`paste_nodes`** requires control, allocates fresh IDs, selects the pasted roots on the destination page and supports undo. Supply `at: {x, y}` to place the group's top-left world bound, or `offset: {x, y}` to translate from its original position. With neither, same-page copies advance by 16 points per axis per paste, while other pages and documents center in the destination page's viewport. Instances reconnect to a copied main or an existing same-document main; otherwise they detach into editable frames with resolved appearance. Nested instances under a detached outer instance also freeze into frames even if their mains were copied. Each conversion adds one to `detached_count`. If an outer main and its instance are pasted without an inner main, the inner instance becomes a frame whose remapped `source` links stay attached to the copied outer main so outer-main edits still propagate while outer overrides survive. Detached or cross-document paste clears `prop_bindings` on frozen subtrees, clears `variant_values` on standalone pasted variant mains, and prunes unavailable `instance_swap` references; `move_nodes` similarly drops `prop_bindings` that leave their defining main's scope. Invalid trees, depth above 48, malformed data or image hash mismatches reject the batch.

**`node`** (all fields optional except `kind`): `kind` = `frame` (`children`, `clip_content` default true, optional `layout`; `component` and `component_set` are read back on mains and sets and created with `create_component` / `create_component_set`) |
`group` (read back only, create with `group_nodes`) | `instance` (read back only, create with `create_instance`, includes `prop_values`) | `rectangle` | `ellipse` | `path` | `text`; `name`, `x`, `y`, `width`, `height` (default 100×100, minimum 0.01), `corner_radius`
`[tl,tr,br,bl]` (frames, instances and rectangles only), `layout_grids` and `mode_overrides` (frames and instances only), `bindings`, `prop_bindings` and `slot_id` (authored main descendants), `rotation` (clockwise degrees, normalised to `(-180,180]`), `opacity`, `visible`, `locked`, `fills`, `stroke`, `flip_x`, `flip_y`, `constraints`, `effects`, `blend_mode`, `export_presets`, `layout_sizing`, `layout_positioning`, `min_width`, `max_width`, `min_height`, `max_height` (plus read-only `source` on materialized instance descendants).

Text fields: `content`, `spans` (`[{start, end, style}]`, default `[]`; edit after creation with `format_text` and `edit_text`), `font_family` (default `Inter`), `font_size` (16), `font_weight` (400), `italic`, `underline`, `strikethrough` (default `false`), `line_height`
(absolute points; omit for the font default), `letter_spacing`, `align` (`left|center|right|justify`),
`sizing` (`fixed|auto_width|auto_height`, default `auto_height`).

**Paint**: `{"type":"solid","color":"#rrggbbaa"}` or
`{"type":"linear_gradient","from":[x,y],"to":[x,y],"stops":[{"offset":0..1,"color":"#rrggbbaa"}, ...]}`.
Use `radial_gradient` with the same fields for a radial fill.
Gradient endpoints are node-relative 0..1 and must differ; at least 2 stops with non-decreasing offsets.
Image paints use `{"type":"image","image":"sha256:<hex>","scale_mode":"fill","opacity":1}` in `fills` or `stroke.paint`
(the hash must already exist in the session's `ImageStore`, otherwise dispatch fails at `path: "image"`).
Choose `fill` (default), `fit`, `crop` or `tile`. Optional `transform` takes six affine coefficients.
Use `edit_paint.append_fill` to append an image or replace `fills` via `update_node` to change its mode.
`get_node` and `query_nodes` return the hash and paint settings alongside the node effects.

**Stroke**: `{paint, width, align: inside|center|outside}`. Optional stroke fields are `dash` (solid by default, or up to 16 nonnegative lengths totalling at least 0.1 point),
`dash_offset` (0), `cap` (`butt` by default, `round` or `square`), `join` (`miter` by default, `round` or `bevel`)
and positive `miter_limit` (4, clamped to at least 1 during tessellation). Round and square caps consume gaps up to the stroke width.
Solid strokes on frames, rectangles and ellipses render on the analytic SDF path (`inside`, `center` or `outside` alignment);
all path strokes and dashed strokes on frames, rectangles and ellipses tessellate centered on the outline (keeping the SDF fill on primitives).

**Flips and constraints**

`flip_x` and `flip_y` reflect local coordinates about the box center before rotation, including glyphs and shadow offsets. False flags may be omitted. `flip_nodes` toggles the selected axis. For multiple roots it also reflects their world centers across the center of the selection’s world bounds. Shift+H and Shift+V invoke the same operation.

`constraints` has independent `horizontal` and `vertical` fields. Start preserves the leading offset and size. End preserves the trailing offset. Both preserves the two margins with a minimum size of 0.01 pt. Center preserves the offset from the center. Scale multiplies position and extent by the parent size ratio.

Resizing a frame or instance applies these rules recursively to direct children, excluding Auto Layout flow children. Absolute children remain eligible. Each scripted resize uses the preceding dimensions. A handle drag uses the gesture’s initial geometry. Hold Cmd to bypass constraints, or pass `ignore_constraints` on the command outside `patch`. In an instance, bypass records overrides for child geometry that would otherwise move or stretch. Ordinary constraint projection leaves unedited child fields linked to the main.

```json
{"type":"flip_nodes","ids":["panel"],"axis":"horizontal"}
{"type":"set_constraints","ids":["panel"],"horizontal":"both","vertical":"center"}
{"type":"update_node","id":"card","patch":{"width":300},"ignore_constraints":true}
```

**Effects and blending**

Replace the ordered `effects` array as a unit, preserving stable, unique per-node IDs. Use `[]` to clear it. Up to 16 entries are accepted, each with `id`, `kind` and `visible` (default true). A `drop_shadow` or `inner_shadow` carries `shadow: {color,x,y,blur,spread}`. A `layer_blur` or `background_blur` carries `blur: {radius}` from 0 through 256. Each blur kind may occur once, including hidden entries. Groups accept only layer blur.

`blend_mode` defaults to `pass_through` on frames, groups and instances and `normal` on leaves. Leaves reject `pass_through`. The 16 compositing modes are `normal`, `multiply`, `screen`, `overlay`, `darken`, `lighten`, `color_dodge`, `color_burn`, `hard_light`, `soft_light`, `difference`, `exclusion`, `hue`, `saturation`, `color` and `luminosity`. Pass-through children see the enclosing backdrop. Choosing Normal or another compositing mode, reducing container opacity or applying layer blur isolates the subtree.

The renderer applies background blur, drop shadows, fills, inner shadows and stroke in that order, then applies layer blur to the result. On rasterized paths and image fills, drop shadows include the stroke. On stroke-only paths the inner shadow paints over the stroke. Node opacity applies once to the combined inner-shadow result. Shadows within a stage paint in array order. Reorder by moving entries with their IDs intact. An instance overrides the whole stack independently of its blend mode. This dispatch batch creates one undo step.

```json
{"commands":[
  {"type":"set_effects","id":"panel","effects":[
    {"id":"cast","kind":"drop_shadow","shadow":{"x":0,"y":4,"blur":12,"spread":0,"color":"#00000033"}},
    {"id":"rim","kind":"inner_shadow","shadow":{"x":0,"y":1,"blur":2,"spread":0,"color":"#ffffff66"}}
  ]},
  {"type":"update_node","id":"panel","patch":{"blend_mode":"multiply"}}
]}
```

**`patch`**: any subset of the node fields above (except `spans`, `export_presets`, `bindings` and `mode_overrides`, which use `format_text`, `set_export_presets`, `bind_variable`/`unbind_variable` and `set_mode_override`), plus `clip_content` and `layout` (frames and instances), `component_description` and `variant_values` (main component frames), `prop_bindings` and nullable `slot_id` (authored main descendants), `fill_rule` (paths) and the text fields (text nodes).
Use `stroke_patch` to update individual fields on an existing stroke (fails with `validation` at `path: "stroke"` if the node has no stroke, or `path: "stroke_patch"` if `stroke` is also present).
A missing key leaves the value unchanged. `layout`, `min_width`, `max_width`, `min_height`, `max_height`, `stroke` and `line_height` accept explicit `null` to remove them.
Locked nodes accept only `{"locked": false}`.

Stored text box sizes follow parley layout for `auto_width` and `auto_height` after each non-gesture batch and when a
document opens. The scene's laid-out-size substitution remains a fallback during an open gesture.

```json
{"type":"update_node","id":"panel","patch":{"opacity":0.8,"effects":[],"fills":[{"type":"solid","color":"#223344ff"}]}}
{"type":"move_nodes","ids":["dot"],"parent":"card","index":0,"preserve_world":true}
```

**`edit_paint`** applies one operation to the current node inside dispatch. Use it to change a field
without reading and replacing the whole style. The inspector uses these same operations.

```json
{"type":"edit_paint","id":"panel","edit":{"stroke_width":4}}
{"type":"edit_paint","id":"panel","edit":{"fill_color":{"index":0,"color":"#112233ff","end":false}}}
```

- `append_fill` takes a paint. `fill_mode` takes `{index, mode}` with `none` (remove), `solid`, `linear` or `radial`
  (switching an `image` slot to a non-`none` mode replaces it with default `#222233ff` ink stops).
  The first missing slot accepts a new fill or a no-op removal for mixed selections.
- `fill_color` takes `{index, color, end}`. Set `end` to false for a solid or the first gradient stop,
  true for the last gradient stop (`fill_color` and `stroke_color` reject `image` paints at `path: "paint"`). Fill indices are zero-based positions at dispatch time.
- `stroke_enabled` adds a missing stroke or removes the stroke. `stroke_color` changes the solid color
  or first gradient stop. `stroke_width` and `stroke_align` take the corresponding stroke field values.
- `shadow_visible` toggles visibility on the first `drop_shadow` in `effects` and appends a default `drop_shadow` when set to true. Use `shadow_color`,
  `shadow_x`, `shadow_y`, `shadow_blur` or `shadow_spread` to edit individual fields on that first `drop_shadow` (use `set_effects` for multiple shadows or inner shadows).

Editing a missing color, width, alignment or shadow field fails with `validation` and rolls back the batch.
For whole-style replacements with `update_node` or edits that depend on a particular fill ordering,
send `expected_rev` to guard the read.

### Auto Layout (v5)

Set a frame's `layout` to `{}` to enable horizontal flow with zero gaps and padding,
start alignment and no wrapping. Supply the complete layout object when changing settings.
Omitted fields take defaults. Use `null` to remove layout and change any hug axes on
that frame to fixed in the same patch.

- `direction` accepts `horizontal` or `vertical`. Use nonnegative `gap`, `padding`
  in top, right, bottom, left order, and `counter_gap` between lines when `wrap` is true.
- `primary_align` accepts `start`, `center`, `end` or `space_between`.
  `counter_align` accepts `start`, `center` or `end`.
- `layout_sizing` contains `horizontal` and `vertical`, each defaulting to `fixed`.
  Use `hug` for text or layout frames and `fill` for children in flow.
  An explicit width or height update switches that axis from hug or fill to fixed.
- `layout_positioning` defaults to `auto`. In a layout frame an explicit x or y update
  on an auto child fails validation at `x` or `y` with "managed by auto layout".
  Use `move_nodes` to reorder (index after removal), or set `layout_positioning` to
  `absolute` in the coordinate patch. Hidden and absolute children stay out of flow.
- Set nonnegative `min_width`, `max_width`, `min_height`, `max_height` or clear each with
  `null`. Minimums cannot exceed maximums.

For example, dispatch this batch and read the settled geometry after it succeeds.
During a gesture, layout settles at commit. A canvas reorder shows an insertion line
until release, and Escape cancels the preview. Dragging an in-flow instance descendant
selects it without starting a reorder.

```json
{
  "commands": [
    {"type":"create_node","id":"row","node":{"kind":"frame","width":320,"height":60,
      "layout":{"direction":"horizontal","gap":8,"padding":[10,12,10,12],"counter_align":"center"}}},
    {"type":"create_node","id":"icon","parent":"row","node":{"kind":"rectangle","width":24,"height":24}},
    {"type":"create_node","id":"body","parent":"row","node":{"kind":"rectangle","height":40,
      "layout_sizing":{"horizontal":"fill","vertical":"fixed"},"min_width":80}}
  ]
}
```

### Components and instances (v5)

Promote one unlocked frame in place with `create_component`. Omit `id` or supply the same id.
Other selections are wrapped in a fitted frame at the frontmost member’s position in the layer order.
A main is a frame with `component: {"description":"…"}`. Its description defaults to the empty string.
Use `update_node` with `patch: {"component_description":"…"}` to edit it. Only main frames accept this field.

```json
{
  "commands": [
    {"type":"create_node","id":"tile","node":{"kind":"rectangle"}},
    {"type":"create_component","id":"master","ids":["tile"],"description":"Tile"},
    {"type":"create_instance","component":"master","id":"copy","x":10,"y":30}
  ]
}
```

The instance root is the first id contributed by `create_instance` to `created_ids`.
Placement is parent-local and follows Auto Layout when in flow. An explicit name overrides the main name.
Use `query_nodes {"kind":"instance"}` or `get_node {"id":"copy"}` to read `component` (main id),
`children`, `clip_content`, `layout` and `overrides`. Follow child ids to read the real, editable nodes.
Each has a `source` id in the enclosing main. Repeated nested instances have distinct source ids.

After commit the tree follows main additions, removals and reordering. Editing a copy pins changed
fields on its outer instance, for example `"overrides":{"tile":["width","fills"]}`.
Root overrides use the main id. Text edits pin `content` (and `text_spans` when styled ranges change; when only one of `content` or `text_spans` is overridden, span endpoints snap to grapheme boundaries of the effective string), path edits pin `path` and image changes
pin the whole `fills` array. Each of `effects`, `export_presets` and `layout_grids` is tracked as a single whole-list override (`effects`, `export_presets`, `layout_grids`). Base text flags (`italic`, `underline`, `strikethrough`), flips (`flip_x`, `flip_y`), `constraints`, `blend_mode`, `stroke` and `layout` remain separate fields.
When the main flattens a rectangle to a path, sync skips its radius override. If the copy loses
Auto Layout, any unsupported `hug` axis becomes `fixed`.
If an inherited size limit conflicts with a local override, the inherited limit temporarily
clamps to the override. This also applies after a selective reset.
Use `{"type":"reset_overrides","ids":["copy"],"fields":["fills"]}` to inherit fills again across
that subtree. Omit `fields` to reset all fields. Detaching freezes the current frame and children,
retaining nested instances (including `instance_swap` slots, promoting their slot-root placement, rotation, opacity, variable bindings and `mode_overrides`) and their local edits. Include a nested root in the same detach to freeze it too.

Structural changes inside an instance fail with validation path `instance`. Edit the main or detach first.
An invalid main, a dependency cycle, or deletion of a main with live instances fails at `component`.
This includes deleting an ancestor. Detach first or include all live copies in the same `delete_nodes`
command. Detaching a non-instance fails at `ids`. All four commands require edit control and support undo.

### Paths and destructive booleans

MCP and CLI use the same `dispatch` commands. A `path` node requires finite, non-degenerate SVG
`path` data in local points. Its `fill_rule` is `nonzero` (default) or `evenodd`. At commit the engine
refits the box and rebases the curve without moving it in world space. Resizing scales the curve.
Read the canonical absolute M/L/Q/C/Z string, fill rule and stroke fields with `get_node` or
`query_nodes {"kind":"path"}` before addressing points.

`edit_path.ops` is a nonempty sequence. Each operation uses zero-based `subpath` and (except for
`close`) `index` in the preceding operation's result. M starts anchor zero. Z and a repeated closing
endpoint add no anchor. All points are absolute local `{"x":10,"y":20}` coordinates before refitting.

- `insert` takes `point` and inserts before the index. The anchor count appends.
- `move` takes `point` and translates attached handles along with the anchor.
- `set_handles` replaces both controls using `incoming` and `outgoing`. Null or omitted clears that
  side. Open endpoints only accept controls on existing segments. Editing converts Q to equivalent C.
- `delete` removes an anchor. `close` closes the subpath.

`flatten_nodes` converts rectangles (including individual corner radii) and ellipses in place,
preserving IDs, stacking, transform and style (stripping `corner_radius:*` variable bindings). Undo restores their original kinds.

`boolean_nodes` uses document paint order regardless of ID order. Select at least two top-level
operands from rectangles, ellipses, frames and paths. The engine closes open contours and combines
outlines in the frontmost operand's parent space. A frame contributes its outline only. The
result is one evenodd path in the frontmost operand's slot. It inherits that operand's style
and default name for `union`, `intersect` and `exclude` (XOR). For `subtract`, it inherits the
bottom operand's style and default name and removes the union of all other operands from it.
Incompatible `corner_radius:*`, `layout_*` and text variable bindings, `mode_overrides` and `prop_bindings` are cleared on the resulting path while path-compatible bindings remain attached.
The command retires the operands and their subtrees. Undo restores them and retires the result ID.

Locked targets or ancestors return `locked`. Validation paths include `path` for invalid SVG,
`ops` for invalid edits, `ids` for invalid flatten targets or duplicate IDs, and `boolean` for
insufficient operands, unsupported kinds, degenerate geometry, disjoint subtraction, empty results
or solver failures. A failure rolls back the batch.

Example dispatch batch

```json
{"commands":[
  {"type":"create_node","id":"base","node":{"kind":"rectangle","width":100,"height":80}},
  {"type":"flatten_nodes","ids":["base"]},
  {"type":"create_node","id":"cut","node":{"kind":"path","path":"M20 20H60V60Z"}},
  {"type":"edit_path","id":"cut","ops":[{"op":"move","subpath":0,"index":1,"point":{"x":70,"y":20}}]},
  {"type":"boolean_nodes","op":"subtract","ids":["base","cut"],"id":"badge","name":"Badge"}
]}
```

### Layout grids and page guides

Read `layout_grids` from `get_node` and `pages[].guides` from `list_pages` before replacing a list.
Pass `[]` to clear it. Both lists persist in v7 and later and participate in undo. The overlays
are excluded from PNG and SVG exports.

All grids have a unique `id` within the frame, `color` (`#rrggbbaa`), `visible` and `kind`.
A `uniform` grid has a positive `size` and finite `offset`. For `columns` or `rows`,
supply `count` (1–256), non-negative `gutter` and `margin`, `align` (`start`, `center`,
`end` or `stretch`) and optional positive `size`.

Example `dispatch` batch for an existing frame and page:

```json
{"commands":[
  {"type":"set_layout_grids","id":"card","grids":[
    {"kind":"uniform","id":"grid","size":8,"offset":0,"color":"#ff00001a","visible":true}
  ]},
  {"type":"set_page_guides","id":"other","guides":[
    {"id":"guide","axis":"vertical","position":100}
  ]},
  {"type":"set_view_options","show_rulers":true,"snapping":true,"smart_guides":true}
]}
```

### Editor state (not undoable)

| Command | Parameters |
|---|---|
| `set_active_page` | `id`. Controller only (rejected for viewers during agent control). Saves and restores camera, selection and expanded layers for this session. Commits idle text, rejects open gestures and IME composition with `busy`. |
| `set_selection` | `ids`, `mode?` (`replace` default, `add`, `toggle`) |
| `set_text_selection` | `anchor`, `caret` |
| `set_composition` | `composition` as `{"text":"に","cursor":1}` or `null` |
| `set_hover` | `id?` |
| `set_tool` | `tool`: `select frame rectangle ellipse pen text hand` |
| `set_view_options` | Optional booleans `snapping` (default `true`), `smart_guides` (`true`), `snap_grids` (`true`), `show_rulers` (`false`), `show_layout_grids` (`true`). Omitted flags stay unchanged. Human viewers can toggle them during agent control. |
| `set_camera` | `x, y, zoom` (zoom clamped to 0.02..256) |
| `zoom_to_fit` | `ids?`. Reserves 20 points at the top and left when rulers are visible. |
| `set_viewport_size` | `width, height` |
| `set_layer_expanded` | `ids, expanded` |

### Gestures

`begin_gesture {label}`, `commit_gesture`, `cancel_gesture`. Document edits made by the gesture's owner while it is
open apply live and collapse into one undo entry on commit. Cancel rolls back document edits and restores
the starting camera for a pan. A single `dispatch` already groups ordinary edits into one undo entry.

A second `pointer_down` from the owner cancels an unfinished drag and starts the new press against
the restored scene. A user press during an agent drag changes only selection. An open gesture lasts
until commit, cancellation or return of control. If `commit_gesture` returns `no_active_gesture`,
re-read the editor state before starting another edit.

### Input, history, files

`input {event}` (see `simulate_input`), `undo`, `redo`, `new_document`, `open {path}`, `save {path?}`.
`undo`, `redo`, `new_document`, `open` and `save` must be the only command in a batch.

## Errors

On success, `structuredContent` matches the tool's advertised `outputSchema`. On failure, the tool sets
`isError: true`, omits `structuredContent` and returns one text block. Parse `content[0].text` as JSON
and read its `error` field. This keeps clients that validate every structured payload from rejecting
the error against the success schema.

For example, deleting an unknown node in the second command returns this MCP result (metadata omitted).

```json
{"isError":true,"content":[{"type":"text","text":"{\"error\":{\"index\":1,\"kind\":\"not_found\",\"message\":\"unknown node missing\"}}"}]}
```

A blocked edit yields this decoded envelope. The CLI prints the same JSON directly.

```json
{"error":{"index":0,"kind":{"busy":{"gesture_label":"Inspector"}},"message":"gesture in progress"}}
```

For `dispatch`, `undo`, `redo`, `simulate_input`, `save` and `open`, a core rejection preserves the full
`DispatchError`. The zero-based `index` identifies the failing command (or event), with 0 for a batch-level
failure such as `stale_revision`. Match on `error.kind` and read `error.message` for details.

| `kind` | Meaning |
|---|---|
| `"not_found"` | unknown node id |
| `"locked"` | node or an ancestor is locked |
| `"invalid_parent"` | parent is neither a frame nor a group, or is inside the moved subtree (creating or moving inside an instance fails with validation at `instance`) |
| `"duplicate_id"` | id is in use or retired |
| `{"validation":{"path":"opacity"}}` | invalid value; `path` names the field |
| `"not_in_control"` | external clients must call `begin_work` first. Panel agents must wait for a user message |
| `{"agent_working":{"agent":{"id":"mcp-1","name":"example","kind":"external"}}}` | another agent controls the editor |
| `"stopped_by_user"` | stop and wait for the user's instruction before resuming |
| `"user_only"` | ask the user to perform the file or document lifecycle action |
| `"stale_revision"` | `expected_rev` differs from the current revision, or an async image/drop ticket's page, document generation, control epoch or fill-replacement target changed before commit |
| `{"busy":{"gesture_label":"Inspector"}}` | an open gesture blocks the command |
| `"no_active_gesture"` | commit without an owned gesture, including after cancellation, or cancel with no open gesture |
| `"io"` | file open/save failure |
| `"not_implemented"` | reserved |

Rotation and arrange commands return `"locked"` for locked targets or ancestors.
For validation failures, inspect `error.kind.validation.path`.

| Path | Meaning |
|---|---|
| `variable`, `binding`, `mode_overrides` | Invalid collection, mode, value or alias chain, incompatible binding target, or unsupported mode owner. |
| `component_set`, `variant_axes`, `variant_values` | Expected a set, valid axes and a unique, complete variant tuple. |
| `prop_id`, `prop`, `prop_bindings`, `value`, `values`, `overrides` | Invalid property definition, conflicting writers, incompatible property value, unavailable variant or rejected override transfer. |
| `export_presets` | More than 16 presets, duplicate ID, ID outside `[A-Za-z0-9_-]{1,64}`, scale outside 0.5–8, or suffix containing a slash, backslash, `..` or control character. |
| `directory`, `jobs`, `jobs.id`, `jobs.preset_ids` | Missing, relative or parent-traversing folder, empty job list, node absent on the requested page, or empty/unknown preset selection. |
| `jobs.filename`, `jobs.png` | Duplicate or unsafe output, filename over 255 bytes, or PNG rendering failure. File I/O errors return `io`. |
| `id`, `range`, `spans`, `style` | Non-text target, invalid grapheme endpoints or empty format range, more than 4096 spans, empty/overlapping/unordered spans, equal adjacent styles, or empty style. |
| `font_family`, `font_weight`, `font_size`, `line_height`, `letter_spacing`, `color` | Blank family, weight outside 1–1000, nonpositive size or line height, nonfinite metrics or malformed color. |
| `svg`, `svg.size`, `svg.security`, `svg.root`, `svg.id` | Supply exactly one source, keep UTF-8 within 8 MiB, use safe well-formed XML within node limits, an SVG root and unique XML IDs. |
| `svg.depth`, `svg.expansion`, `svg.use`, `svg.element`, `svg.parent` | Excess nesting or expansion, cyclic or missing references, unsupported strict-mode element or invalid container. |
| `svg.length`, `svg.viewBox`, `svg.transform`, `svg.radii`, `svg.path`, `svg.points`, `svg.effects`, `svg.stroke` | Invalid geometry, transform, effect or stroke metadata, missing points or unsupported image stroke. |
| `svg.node`, `svg.region`, `svg.scale`, `svg.image` | Missing export node, invalid region or padding, invalid SVG scale or missing image in the snapshot. |
| `version` | Unsupported file version. For “saved by a newer Kyanbasu”, open with a newer build. |
| `page`, `pages` | Deleting the last page, invalid or colliding page ID, missing destination page without `parent`, explicit `page` conflicting with `parent`'s owning page, or v5 file already containing `pages`. |
| `name`, `index`, `color` | Trimmed page name outside 1–128 characters, out-of-range page or child insertion index, or invalid `#rrggbbaa` colour. |
| `fragment`, `fragment.size`, `fragment.nodes`, `fragment.id`, `fragment.origin`, `fragment.images`, `fragment.hash` | Missing `KYAN/1 ` prefix or invalid fragment header/JSON (`fragment`), fragment exceeding 8 MiB UTF-8 (`fragment.size`), empty roots or > 10,000 nodes (`fragment.nodes`), duplicate fragment node IDs (`fragment.id`), `origin` mismatching root world bounds (`fragment.origin`), unreferenced or missing embedded image map entries (`fragment.images`), or image bytes mismatching their `sha256:<hex>` key (`fragment.hash`). |
| `group` | Groups cannot have fills, stroke, nonzero corner radii, or effects other than `layer_blur`. |
| `effects`, `effects.id`, `effects.blur` | More than 16 entries in `effects` (`effects`), invalid or duplicate per-node effect `id` (`effects.id`), blur radius outside `0–256` or non-finite, or more than one `layer_blur` or `background_blur` on a node including hidden entries (`effects.blur`). |
| `shadow`, `blend_mode` | Non-finite shadow `x`, `y`, `blur` or `spread`, negative `blur`, invalid `#rrggbbaa` colour, or `edit_paint` `shadow_*` when no `drop_shadow` exists (`shadow`); `"pass_through"` set on a leaf node (`blend_mode`). |
| `layout_grids`, `frame`, `guides` | Non-empty `layout_grids` on a non-frame/non-instance node, invalid or duplicate grid `id`, invalid `#rrggbbaa` colour, non-positive/non-finite `uniform` `size` or non-finite `offset`, `columns`/`rows` `count` outside `1–256`, negative/non-finite `gutter`/`margin`, or non-positive/non-finite optional `size` (`layout_grids`); `set_layout_grids` targeting a non-frame node (`frame`); invalid or duplicate guide `id` or non-finite `position` in `set_page_guides` (`guides`). |
| `zoom`, `delta` | Non-positive or non-finite `zoom`, or non-finite `delta` in `query_snap`. |
| `image`, `image.hash` | Invalid image reference, missing blob or embedded bytes that do not match their hash. |
| `image.opacity`, `image.transform` | Opacity outside 0–1 or non-finite transform entries. |
| `image.size`, `image.dimensions` | Encoded image exceeds 32 MiB or dimensions fall outside 1–8192 pixels per side. |
| `image.format`, `image.data` | Unsupported format (only PNG and JPEG), invalid base64, or corrupt or indexed PNG data. |
| `children` | Direct `create_node` of a group or with populated children. Use `group_nodes` or create children separately. |
| `id` | Node ID must be 1–64 ASCII alphanumeric, `_` or `-` characters, a text command targeted a non-text node, or `create_component` on a single frame supplied a different `id`. |
| `ids` | Invalid selection, including empty `ids` (`set_constraints`, `query_snap`, Z-order), duplicate IDs, `query_snap` targets outside the queried page, non-groups for ungroup, non-rectangles/ellipses for `flatten_nodes`, non-instances for `detach_instance`, non-instance/non-descendant targets for `reset_overrides`, or fewer than three nodes for automatic distribution (two with explicit spacing). |
| `x`, `y` | Non-finite coordinate, or explicit `x`/`y` update on an `auto` child inside a layout container (`"managed by auto layout"`). |
| `layout`, `layout_sizing` | Negative or non-finite `gap`, `counter_gap` or `padding`, non-null `layout` patched on a non-frame/non-instance node, or `hug` sizing set on a node that is neither `text` nor a layout container. |
| `min_width`, `max_width`, `min_height`, `max_height` | Negative or non-finite size limit, or minimum exceeding maximum. |
| `clip_content` | `clip_content` patched on a node that is neither a `frame` nor an `instance`. |
| `component`, `component_description` | Unknown or non-main `component` target, `create_node` with `component` set, promoting an existing main, component dependency cycle or nesting depth > 48, deleting a main (or ancestor of a main) that still has live instances outside the delete batch, or `component_description` patched on a non-main node. |
| `instance` | Direct `create_node` of `kind: "instance"` or with `source` set, direct `update_node`, `edit_text` or `bind_variable` on an exposed property field of an instance copy, `set_instance_variant` / `set_instance_property` / `reset_instance_properties` on a nested `source`-linked instance, or structural edit inside an instance (`create_node`, `create_instance`, `delete_nodes`, `duplicate_nodes`, `bring_to_front`, `bring_forward`, `send_backward`, `send_to_back`, `move_nodes`, `group_nodes`, `ungroup_nodes`, `flatten_nodes`, `boolean_nodes`, `create_component`, or `detach_instance` on a nested `source`-linked instance without its outer owner). |
| `path`, `fill_rule` | Invalid, non-finite or degenerate SVG path data, or `fill_rule` patched on a non-path node. |
| `ops` | Empty `edit_path.ops`, out-of-range `(subpath, index)`, invalid open-endpoint handle, non-path target or degenerate result. |
| `boolean` | Fewer than two top-level operands, unsupported operand kind, disjoint subtraction, empty/degenerate output or solver failure. |
| `stroke.dash`, `stroke.dash_offset`, `stroke.miter_limit`, `stroke_patch` | Invalid dash array (> 16 entries, negative entry, or non-empty sum < 0.1), non-finite dash offset, non-positive miter limit, or `stroke` combined with `stroke_patch`. |
| `range`, `selection`, `cursor`, `text_edit`, `created_empty` | Out-of-bounds Unicode scalar offsets (`edit_text` or `set_text_selection`), composition cursor past marked text, inline editor command with no active `text_edit`, or `created_empty: true` without an isolated unsaved empty text creation. |
| `to` | Parent alignment requested for a root. |
| `by`, `pivot` | Rotation angle and world pivot coordinates must be finite. |
| `spacing` | Explicit spacing must be finite and non-negative. |

`begin_work` returns `busy` during a user gesture. Nested gestures, history and file commands
are also blocked while a gesture is open. Check `get_editor_state` before retrying a blocked edit.

Tool errors without a command index may omit `index`. The same envelope carries `not_found` for a missing
`get_node` ID, `invalid_arguments` for arguments the tool cannot decode, `export` for rendering or
layout failures, `io` for PNG write failures and `internal` for a failed worker task.

```json
{"error":{"kind":"export","message":"invalid region or scale"}}
```

### Rotation and export notes

Dragging a `rotate` handle opens one `Rotate` gesture and creates one undo entry. Rotation is clockwise degrees in y-down space around the oriented box centre. Shift snaps a single node's local rotation angle, or a multi-selection delta, to 15 degrees. A rotated single-node resize projects the pointer into local axes and keeps the opposite handle fixed (or the box centre when Alt is held). Multi-node resize keeps uniform and 90-degree-relative members exact. Other relative angles use the approximation `w' = w·hypot(sx·cosφ, sy·sinφ)` and `h' = h·hypot(sx·sinφ, sy·cosφ)` with rotation unchanged, so no skew is introduced.
Rotation is stored as clockwise degrees in y-down space and normalised to `(-180, 180]`. A shadow's `x` and `y` offsets are local to the node and therefore rotate and mirror with it. For a node region, `export_png` crops to world-space `visual_bounds`, including stroke/miter extent, rotated shadows and layer blur (plus visible descendants for groups and unclipped frames).

### Groups and arrange

`group_nodes` takes explicit `ids` and optionally `id` and `name`. It creates a group at the frontmost member's slot,
reparents members while preserving their world corners, and fits the group to the oriented child boxes at transaction
completion. Empty groups are retired in that same transaction. `ungroup_nodes` restores children at the group's slot,
composing the group's transform, opacity and visibility into each child.

`align_nodes` accepts `left`, `center`, `right`, `top`, `middle` or `bottom`. It aligns world AABBs to the selection,
or to the parent for a one-node selection. `distribute_nodes` accepts `horizontal` or `vertical`, equalising AABB gaps
or using an explicit non-negative `spacing`. All four commands are undoable document commands and reject locked nodes.
For example, a deterministic agent batch is

```json
{"commands":[
    {"type":"create_node","id":"board","node":{"kind":"frame","width":400,"height":300}},
    {"type":"create_node","id":"card-a","parent":"board","node":{"kind":"frame","x":50,"width":100,"height":60}},
    {"type":"create_node","id":"card-b","parent":"board","node":{"kind":"frame","x":200,"width":100,"height":60}},
    {"type":"rotate_nodes","ids":["card-a"],"by":45},
    {"type":"group_nodes","ids":["card-a","card-b"],"id":"cards"},
    {"type":"align_nodes","ids":["cards"],"align":"middle","to":"parent"}
]}
```

The same JSON is accepted by the CLI as `Kyanbasu --cli call dispatch '<json>'`.
Translation-only text computes the four horizontal atlas subpixel bins from world x and snaps glyph quad origins to device pixels. Rotated text computes horizontal subpixel bins from node-local glyph x without pixel-origin snapping and samples the atlas mask bilinearly. Selection outlines and handles also snap in pixel space when their transform is translation-only, while rotated outlines retain their oriented geometry.

### Marquee selection and group promotion

`simulate_input` uses the normal Select tool for marquee selection. A drag that starts on empty canvas, or a
two-point-or-more drag from the body of an unselected root frame with children, opens a `Select` gesture. Each move
replaces the selection with the press-time base plus nodes whose oriented bounding box intersects the marquee. The
intersection is an OBB/SAT test, so an AABB corner miss does not select a rotated node. Shift keeps the press-time
selection as the additive base. Groups count as units. A root frame is selected only when fully enclosed,
otherwise its direct children are candidates. Hidden and locked nodes are excluded. A click on a frame still selects the frame. `acquire` reports
`{"busy":{"gesture_label":"Select"}}` while the marquee is active. Escape, pointer cancel and lost-pointer-up
recovery cancel it and restore the press-time selection. Marquee changes never create an undo entry. The viewer input
surface keeps click and Shift-toggle selection and does not open a marquee.

`hit_test` accepts optional `deep: true`. The default canvas hit promotes a child hit to the outermost group
with no selected strict descendant (so without `deep: true`, `hit_test` depends on the current selection). Selecting the group itself keeps it draggable as a unit. Handle hits retain their selected target. A
double-click enters one level and Cmd-click (or `deep: true`) returns the deepest hit. Shift toggles the promoted id.

### Inline text editing

All six commands (`begin_text_edit`, `end_text_edit`, `edit_text`, `format_text`, `set_text_selection`, `set_composition`) require exclusive control. Agents call `begin_work` first.
Offsets count Unicode scalars from zero, including the cursor within marked text.
For example, replacing `[1,2)` in `🙂ab` changes only `a`. Out-of-range offsets fail.
`set_text_selection` and `edit_text` snap resulting carets and selection endpoints to extended grapheme cluster boundaries so multi-scalar emoji and combining sequences stay intact.

Use `edit_text` to replace the half-open range `[start,end)` on an unlocked text
node. Equal offsets insert. Empty replacement text deletes. This works on its own.
During a session on that node the replacement updates the document and splices `spans` immediately
(inheriting the left-neighbor span overlaid with `text_edit.pending`),
collapses the selection after the replacement and clears composition.
Use `format_text` on `[start,end)` (`start < end` on grapheme boundaries) either standalone or inside an active session on that node without closing `text_edit`, or pass `start == end` at an active collapsed caret to update `text_edit.pending` (moving the selection clears `pending`; active IME composition rejects `format_text` with `busy`).

For deterministic tests, `begin_text_edit` places the caret at the end. Reserve
`created_empty:true` for a freshly created empty Text-tool node. Create it and
begin in the same batch or immediately after its standalone creation. Cancelling
or finishing empty discards that node. Selection and composition update editor
state only and create no undo entries. Preedit never enters files or history.
Commit candidate text explicitly with `edit_text`. Passing `null` clears the mark.

`end_text_edit` with `commit:true` groups changes as one **Edit text** undo step.
With `false` it restores the base. Other document commands, Undo, Redo, controller
Save and takeover finish idle edits first. During composition takeover returns
`busy` with `gesture_label:"Edit text"`. Save writes only committed content.
Stop cancels the agent's open edit. Returning control voluntarily keeps committed
characters and drops the mark. Inspector Content updates return `busy` while editing.
