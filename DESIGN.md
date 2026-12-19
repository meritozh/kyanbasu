# Kyanbasu desktop shell

Reserve the center for the canvas. Keep tools in a single horizontal strip,
a compact layer list on the left and a scrolling inspector on the right.
Use the system light and dark semantic tokens. Foreground denotes values,
muted foreground denotes labels, primary marks the current tool and accent
marks selected rows. Swatches display document colors directly.

Use a 4 pt grid with 8 pt field gaps, 12 pt labels, 14 pt titles, 28 pt
fields and 32 pt rows. The outline icons share a 24 unit grid. Every button
has a keyboard focus ring and an accessible name.

## Motion inventory

- Buttons and tool choices use a 150 ms color transition for hover and
  selection, immediate press opacity and a visible focus outline.
- Row selection and disclosure change immediately to track the Rust tree.
  Inspector sections switch immediately so a new selection never shows
  the previous values. The opacity thumb follows the pointer directly.
- Native scrolling, alerts and file panels use system motion. Disable
  control transitions with the reduced motion media variant.

## Agent panel and control strip

The Agent button toggles a 320 pt column to the right of the inspector.
It opens by default. Keep the window at least 1120 pt wide to leave room
for the canvas. The header selects Claude (default) or Codex. Keep the
multiline composer below the transcript. Return sends and Shift+Return
inserts a line break. Follow streaming replies while near the bottom and
preserve the reading position when scrolled up.

Use a muted surface for user messages, Markdown for replies and compact
status rows for tools. Show permission details and the available one-time
choices inline. A pending request keeps control with the agent.

While an agent works, show its name and Stop in the toolbar even when the
panel is closed. Dim editing actions and keep inspector values readable.
Selection, layer disclosure, zoom and Save remain available. Stop returns
editing immediately. A new message resumes the conversation once cancellation
finishes.
