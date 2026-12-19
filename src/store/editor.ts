import { Kyanbasu } from "kyanbasu-native";
import { report } from "../ui/Controls";

type Solid = { type: "solid"; color: string };
type Gradient = {
  type: "linear_gradient";
  from: number[];
  to: number[];
  stops: { offset: number; color: string }[];
};
export type Paint = Solid | Gradient;
export type Stroke = { paint: Paint; width: number; align: string };
export type Shadow = { color: string; x: number; y: number; blur: number; spread: number; visible: boolean };
export type Node = {
  id: string;
  name: string;
  kind: string;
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

export const [layers, selection, inspector, history, toolCamera, docMeta, control] = await Promise.all([
  Kyanbasu.layers(),
  Kyanbasu.selection(),
  Kyanbasu.inspector(),
  Kyanbasu.history(),
  Kyanbasu.toolCamera(),
  Kyanbasu.docMeta(),
  Kyanbasu.control(),
]);

export const canEdit = () => control().owner === "user";
export const nodes = () => inspector() as Node[];

type Command = { type: string; [key: string]: unknown };
export function dispatch(...commands: Command[]) {
  const result = Kyanbasu.dispatch(commands) as { message?: string; kind?: string | { agent_working?: unknown } };
  if (typeof result.kind === "object" && result.kind.agent_working) return;
  if (result.message) report(result.message);
}

export function edit(patch: Partial<Omit<Node, "fills" | "stroke" | "shadow">>, scrub = false) {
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

export function arrange(type: string, extra: Record<string, unknown> = {}) {
  const ids = nodes().map((n) => n.id);
  if (!canEdit() || !ids.length) return;
  dispatch({ type, ids, ...extra });
}
