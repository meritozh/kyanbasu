import { randomUUID } from "crypto";
import { Kyanbasu } from "kyanbasu-native";
import { report } from "../ui/Controls";

type Solid = { type: "solid"; color: string };
type Gradient = {
  type: "linear_gradient" | "radial_gradient";
  from: number[];
  to: number[];
  stops: { offset: number; color: string }[];
};
export type Paint = Solid | Gradient;
export type Stroke = {
  paint: Paint;
  width: number;
  align: string;
  dash: number[];
  dash_offset: number;
  cap: "butt" | "round" | "square";
  join: "miter" | "round" | "bevel";
  miter_limit: number;
};
export type Shadow = { color: string; x: number; y: number; blur: number; spread: number; visible: boolean };
export type Node = {
  id: string;
  parent: string | null;
  locked: boolean;
  name: string;
  kind: string;
  path?: string;
  fill_rule?: "nonzero" | "evenodd";
  x: number;
  y: number;
  width: number;
  height: number;
  rotation: number;
  corner_radius: number[];
  opacity: number;
  fills: Paint[];
  stroke: Stroke | null;
  shadow: Shadow | null;
  content?: string;
  font_size?: number;
  font_weight?: number;
  align?: string;
};

export const [layers, selection, inspector, history, toolCamera, docMeta, control, inlineInput] = await Promise.all([
  Kyanbasu.layers(),
  Kyanbasu.selection(),
  Kyanbasu.inspector(),
  Kyanbasu.history(),
  Kyanbasu.toolCamera(),
  Kyanbasu.docMeta(),
  Kyanbasu.control(),
  Kyanbasu.inlineInput(),
]);

export const canEdit = () => control().owner === "user";
export const nodes = () => inspector() as Node[];

type Command = { type: string; [key: string]: unknown };
export function dispatch(...commands: Command[]) {
  const result = Kyanbasu.dispatch(commands) as { message?: string; kind?: string | { agent_working?: unknown } };
  if (typeof result.kind === "object" && result.kind.agent_working) return;
  if (result.message) report(result.message);
}

export function edit(patch: Partial<Omit<Node, "fills" | "stroke" | "shadow">> & { stroke_patch?: Partial<Stroke> }, scrub = false) {
  const commands: Command[] = nodes().map((n) => ({ type: "update_node", id: n.id, patch }));
  if (scrub && !Kyanbasu.scrubbing()) commands.unshift({ type: "begin_gesture", label: "Opacity" });
  dispatch(...commands);
}

type PaintEdit =
  | { append_fill: Paint }
  | { fill_mode: { index: number; mode: string } }
  | { fill_color: { index: number; color: string; end: boolean } }
  | { stroke_enabled: boolean }
  | { stroke_color: string }
  | { stroke_width: number }
  | { stroke_align: string }
  | { shadow_visible: boolean }
  | { shadow_color: string }
  | { shadow_x: number }
  | { shadow_y: number }
  | { shadow_blur: number }
  | { shadow_spread: number };

export function editPaint(edit: PaintEdit) {
  dispatch(...nodes().map(({ id }) => ({ type: "edit_paint", id, edit })));
}

export function endScrub(cancel = false) {
  if (Kyanbasu.scrubbing()) dispatch({ type: cancel ? "cancel_gesture" : "commit_gesture" });
}

function unlocked(node: Node, excludedParents?: Set<string>): boolean {
  while (!node.locked) {
    if (!node.parent) return true;
    if (excludedParents?.has(node.parent)) return false;
    const parent = Kyanbasu.node(node.parent) as Node | null;
    if (!parent) return false;
    node = parent;
  }
  return false;
}

export const canGroup = () => canEdit() && nodes().some((n) => unlocked(n));
export const canUngroup = () => canEdit() && nodes().some((n) => n.kind === "group" && unlocked(n));

export const pathActions = ["Union", "Subtract", "Intersect", "Exclude", "Flatten"];
export function canApplyPath(label: string) {
  const selected = nodes();
  const flatten = label === "Flatten";
  if (!canEdit() || selected.length < (flatten ? 1 : 2)) return false;
  const ids = new Set(selected.map((n) => n.id));
  return selected.every((n) => unlocked(n, ids) && (n.kind === "rectangle" || n.kind === "ellipse"
    || (!flatten && (n.kind === "path" || n.kind === "frame"))));
}

export function applyPath(label: string) {
  if (!canApplyPath(label)) return;
  const ids = nodes().map((n) => n.id);
  if (label === "Flatten") return dispatch({ type: "flatten_nodes", ids });
  const id = randomUUID();
  dispatch({ type: "boolean_nodes", ids, id, op: label.toLowerCase() }, { type: "set_selection", ids: [id] });
}

export function arrange(type: string, extra: Record<string, unknown> = {}) {
  if (!canEdit()) return;
  let selected = nodes();
  if (type === "group_nodes") selected = selected.filter((n) => unlocked(n));
  if (type === "ungroup_nodes") selected = selected.filter((n) => n.kind === "group" && unlocked(n));
  const ids = selected.map((n) => n.id);
  if (!ids.length) return;
  if (type === "group_nodes") {
    const id = randomUUID();
    dispatch({ type, ids, id }, { type: "set_selection", ids: [id] });
    return;
  }
  dispatch({ type, ids, ...extra });
}
