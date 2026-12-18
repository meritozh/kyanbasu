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

export const [layers, selection, inspector, history, toolCamera, docMeta] = await Promise.all([
  Kyanbasu.layers(),
  Kyanbasu.selection(),
  Kyanbasu.inspector(),
  Kyanbasu.history(),
  Kyanbasu.toolCamera(),
  Kyanbasu.docMeta(),
]);

export const nodes = () => inspector() as Node[];

type Command = { type: string; [key: string]: unknown };
export function dispatch(...commands: Command[]) {
  const result = Kyanbasu.dispatch(commands) as { message?: string };
  if (result.message) report(result.message);
}

export function edit(patch: (n: Node) => Partial<Node>, scrub = false) {
  const commands: Command[] = nodes().map((n) => ({ type: "update_node", id: n.id, patch: patch(n) }));
  if (scrub && !Kyanbasu.scrubbing()) commands.unshift({ type: "begin_gesture", label: "Opacity" });
  dispatch(...commands);
}

export function endScrub(cancel = false) {
  if (Kyanbasu.scrubbing()) dispatch({ type: cancel ? "cancel_gesture" : "commit_gesture" });
}
