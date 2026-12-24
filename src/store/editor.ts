import { otherInputFocused, textInputFocused } from "./focus";
import { Clipboard, signal } from "nsh";
import { randomUUID } from "crypto";
import { Kyanbasu } from "kyanbasu-native";
import { report } from "../ui/Controls";

export type ExportPreset = { id: string; format: "png" | "svg"; scale: number; suffix: string; outline_text?: boolean };

type Solid = { type: "solid"; color: string };
type Gradient = {
  type: "linear_gradient" | "radial_gradient";
  from: number[];
  to: number[];
  stops: { offset: number; color: string }[];
};
export type ImagePaint = {
  type: "image";
  image: string;
  scale_mode: "fill" | "fit" | "crop" | "tile";
  opacity: number;
  transform?: number[];
};
export type Paint = Solid | Gradient | ImagePaint;
export type Blur = { radius: number };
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
export type Shadow = { color: string; x: number; y: number; blur: number; spread: number };
export type AutoLayout = {
  direction: string;
  gap: number;
  padding: number[];
  primary_align: string;
  counter_align: string;
  wrap: boolean;
  counter_gap: number;
};
export type Constraint = "start" | "end" | "both" | "center" | "scale";
export type Effect = { id: string; visible: boolean } & (
  | { kind: "drop_shadow" | "inner_shadow"; shadow: Shadow }
  | { kind: "layer_blur" | "background_blur"; blur: Blur }
);
export type LayoutGrid = { id: string; visible: boolean; color: string } & (
  | { kind: "uniform"; size: number; offset: number }
  | { kind: "columns" | "rows"; count: number; gutter: number; margin: number;
      align: "start" | "center" | "end" | "stretch"; size: number | null }
);
export type Axis = { name: string; values: string[] };
export type Prop = { type: "text" | "boolean" | "instance_swap"; name: string; default: string | boolean };
export type Definition = { description: string; properties?: Record<string, Prop>; variant_values?: Record<string, string> };
export type ComponentSet = Definition & { variant_axes: Axis[]; default_variant: string };
export type Collection = { id: string; name: string; default_mode: string; modes: { id: string; name: string }[] };
export type Variable = { id: string; name: string; collection: string; kind: "color" | "number" | "string" | "boolean";
  values: Record<string, Record<string, string | number | boolean>> };
export type Node = {
  bindings?: Record<string, string>;
  mode_overrides?: Record<string, string>;
  prop_bindings?: Record<string, string>;
  slot_id?: string;
  component_set?: ComponentSet;
  prop_values?: Record<string, Record<string, string | boolean>>;
  children?: string[];
  layout_grids?: LayoutGrid[];
  component?: string | Definition;
  source?: string;
  layout?: AutoLayout | null;
  layout_sizing?: { horizontal: string; vertical: string };
  layout_positioning?: string;
  min_width?: number | null;
  max_width?: number | null;
  min_height?: number | null;
  max_height?: number | null;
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
  effects?: Effect[];
  export_presets?: ExportPreset[];
  blend_mode?: string;
  flip_x?: boolean;
  flip_y?: boolean;
  constraints?: { horizontal: Constraint; vertical: Constraint };
  content?: string;
  spans?: { start: number; end: number; style: TextStyle }[];
  italic?: boolean;
  underline?: boolean;
  strikethrough?: boolean;
  line_height?: number | null;
  letter_spacing?: number;
  font_size?: number;
  font_weight?: number;
  align?: string;
};

export const [pages, activePage, layers, components, selection, inspector, history, toolCamera, docMeta, control, inlineInput, variableSnapshot] = await Promise.all([
  Kyanbasu.pages(),
  Kyanbasu.activePage(),
  Kyanbasu.layers(),
  Kyanbasu.components(),
  Kyanbasu.selection(),
  Kyanbasu.inspector(),
  Kyanbasu.history(),
  Kyanbasu.toolCamera(),
  Kyanbasu.docMeta(),
  Kyanbasu.control(),
  Kyanbasu.inlineInput(),
  Kyanbasu.variables(),
]);

export const variables = () => (variableSnapshot().store ?? { collections: [], variables: {} }) as {
  collections: Collection[]; variables: Record<string, Variable>;
};
export const variantWarning = signal("");
export const canEdit = () => control().owner === "user";
export const nodes = () => inspector() as Node[];

export function hasLayoutParent(n: Node) {
  return !!n.parent && !!(Kyanbasu.node(n.parent) as Node | null)?.layout;
}

type Command = { type: string; [key: string]: unknown };
export const pageError = signal("");
export function dispatch(...commands: Command[]) {
  const result = Kyanbasu.dispatch(commands) as { warnings?: string[]; message?: string; kind?: string | { agent_working?: unknown } };
  if (typeof result.kind === "object" && result.kind.agent_working) return;
  variantWarning.set(result.warnings?.join("\n") ?? "");
  const deletingPage = commands[0]?.type === "delete_page";
  pageError.set(deletingPage ? result.message ?? "" : "");
  if (result.message && !deletingPage) report(result.message);
}

export function patchSelection(patch: (node: Node) => Partial<Node>) {
  // Signals may lag a preceding edit. Preserve sibling fills and effect fields.
  const commands: Command[] = [];
  for (const { id } of nodes()) {
    const current = Kyanbasu.node(id) as Node | null;
    if (!current) return;
    commands.push({ type: "update_node", id, patch: patch(current) });
  }
  dispatch(...commands);
}

export function editImage(index: number, changes: Partial<ImagePaint>) {
  patchSelection((node) => {
    const fills = [...node.fills];
    const current = fills[index];
    if (current?.type === "image") fills[index] = { ...current, ...changes };
    return { fills };
  });
}

function pastePoint() {
  const camera = toolCamera();
  return { x: (camera.width / 2 - camera.x) / camera.zoom, y: (camera.height / 2 - camera.y) / camera.zoom };
}

export async function chooseSvg() {
  if (!canEdit()) return;
  const generation = docMeta().generation;
  const page = activePage();
  try {
    const path = await Kyanbasu.pickSvgPath();
    if (path && canEdit() && page === activePage() && generation === docMeta().generation)
      await Kyanbasu.importSvg({ path, ...pastePoint() });
  } catch (error) { report(String(error)); }
}

export async function exportArtwork(id?: string) {
  try {
    if (id) await Kyanbasu.exportBatch(id);
    else await Kyanbasu.exportSvg();
  } catch (error) { report(String(error)); }
}

export async function chooseImage(index?: number) {
  if (!canEdit()) return;
  const generation = docMeta().generation;
  const targets = nodes();
  try {
    const path = await Kyanbasu.pickImagePath();
    if (!path || !canEdit() || generation !== docMeta().generation) return;
    if (index === undefined) {
      await Kyanbasu.importImage(path);
    } else if (targets === nodes()) {
      await Kyanbasu.loadImage(path, targets.map((node) => node.id), index);
    }
  } catch (error) {
    report(String(error));
  }
}

export function edit(patch: Partial<Omit<Node, "fills" | "stroke" | "effects">> & { stroke_patch?: Partial<Stroke>; component_description?: string }, scrub = false) {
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

export function selectedMain() {
  const [n] = nodes();
  return nodes().length === 1 && n?.kind === "frame" && n.component ? n : undefined;
}

// The outer instance owns overrides even for nested materializations.
export function instanceOwner(node: Node) {
  while (node.source && node.parent) {
    const parent = Kyanbasu.node(node.parent) as Node | null;
    if (!parent) return;
    node = parent;
  }
  return node.kind === "instance" ? node : undefined;
}

export const selectedInstances = () => nodes().filter((n) => n.kind === "instance" && !n.source);
export const instanceTargets = () => nodes().filter((n) => n.kind === "instance" || n.source);

export function targetMain() {
  const target = instanceTargets()[0];
  const id = target && instanceOwner(target)?.component;
  return id ? components().find((main) => main.id === id) : undefined;
}

export function canGoToMain() {
  const main = targetMain();
  return !!main && (canEdit() || main.page === activePage());
}

export function goToMain() {
  const main = targetMain();
  if (!main || !canGoToMain()) return;
  const commands: Command[] = [];
  if (main.page !== activePage()) commands.push({ type: "set_active_page", id: main.page });
  dispatch(...commands, { type: "set_selection", ids: [main.id] }, { type: "zoom_to_fit", ids: [main.id] });
}

export function canCombine() {
  const selected = nodes();
  const ids = new Set(selected.map(n => n.id));
  return selected.length >= 2 && selected.every(n => n.kind === "frame" && n.component && !n.source &&
    unlocked(n, ids) && !components().some(c => c.id === n.parent && c.defaultVariant));
}

export function combine() {
  if (!canEdit() || !canCombine()) return;
  const id = randomUUID();
  dispatch({ type: "create_component_set", ids: nodes().map(n => n.id), id }, { type: "set_selection", ids: [id] });
}

export function eligibleComponent() {
  const selected = nodes();
  const ids = new Set(selected.map((n) => n.id));
  return !!selected.length && !selectedMain() && !canCombine() && !selected.some(n => n.component_set) &&
    selected.every((n) => !n.source && unlocked(n, ids));
}

export function createComponent() {
  if (!canEdit() || !eligibleComponent()) return;
  const selected = nodes();
  const id = selected.length === 1 && selected[0].kind === "frame" ? selected[0].id : randomUUID();
  dispatch({ type: "create_component", ids: selected.map((n) => n.id), id }, { type: "set_selection", ids: [id] });
}

export function createInstance(component = selectedMain()?.id) {
  if (!component || !canEdit()) return;
  const main = Kyanbasu.node(component) as Node | null;
  if (!main) return;
  const camera = toolCamera();
  const x = (camera.width / 2 - camera.x) / camera.zoom - main.width / 2;
  const y = (camera.height / 2 - camera.y) / camera.zoom - main.height / 2;
  const id = randomUUID();
  dispatch({ type: "create_instance", component, x, y, id }, { type: "set_selection", ids: [id] });
}

export function detachInstance(owner?: Node) {
  if (!canEdit()) return;
  const ids = owner ? [owner.id] : selectedInstances().map((n) => n.id);
  if (ids.length) dispatch({ type: "detach_instance", ids });
}

export function resetOverrides() {
  const ids = instanceTargets().map((n) => n.id);
  if (canEdit() && ids.length) dispatch({ type: "reset_overrides", ids });
}

export async function copyCanvas(cut: boolean, clipboard: Pick<typeof Clipboard, "writeText" | "readText"> = Clipboard) {
  const ids = selection();
  if ((cut && !canEdit()) || textInputFocused() || !ids.length) return;
  try {
    const { fragment, rev } = Kyanbasu.copyNodes(ids) as { fragment: string; rev: string };
    const status = await clipboard.writeText(fragment);
    // Hosts without a write acknowledgement must prove the bytes landed before Cut.
    if (status === "failed" || (status === "requested" && await clipboard.readText() !== fragment))
      throw new Error("Clipboard write failed");
    if (cut && canEdit() && !textInputFocused()) Kyanbasu.finishCut(ids, rev);
  } catch (error) {
    report(String(error));
  }
}

export function imagePath(url: string) {
  const file = /^file:\/\/(?:localhost)?(\/[^?#]*)$/i.exec(url);
  if (!file) return;
  try {
    const path = decodeURIComponent(file[1]);
    if (!path.startsWith("//") && !path.includes("\0") && /\.(png|jpe?g|svg)$/i.test(path)) return path;
  } catch { /* Ignore malformed file URLs. */ }
}

type Point = { x: number; y: number };

export async function dropImages(uris: string[], canvas: import("nsh").ViewRef | null, position?: Point) {
  const paths = uris.map(imagePath).filter(path => path !== undefined);
  if (!canEdit() || !paths.length) return;
  const generation = docMeta().generation;
  const page = activePage();
  try {
    const origin = position && (await canvas?.measure())?.pagePosition;
    if (!canEdit() || page !== activePage() || generation !== docMeta().generation) return;
    if (position && !origin) throw new Error("Canvas position unavailable");
    const camera = toolCamera();
    const x = position && origin ? position.x - origin.x : camera.width / 2;
    const y = position && origin ? position.y - origin.y : camera.height / 2;
    const { at } = Kyanbasu.canvasTarget(x, y) as { at: Point };
    await Kyanbasu.dropImages(paths, at.x, at.y);
  } catch (error) {
    report(String(error));
  }
}

export async function pasteCanvas(clipboard: Pick<typeof Clipboard, "readText" | "readFiles" | "readImage"> = Clipboard, at?: Point) {
  const generation = docMeta().generation;
  const page = activePage();
  const ready = () => canEdit() && !textInputFocused() && generation === docMeta().generation && page === activePage();
  if (!ready()) return;
  try {
    const text = await clipboard.readText();
    if (!ready()) return;
    if (text.startsWith("KYAN/1 ")) return await Kyanbasu.pasteNodes(text, at ?? null);
    if (/^<svg(?:\s|\/?>)/.test(text.trimStart()))
      return await Kyanbasu.importSvg({ data: text.trimStart(), ...(at ?? pastePoint()) });
    // Finder also offers the file's icon as TIFF. Prefer the actual file.
    const rawFiles = await clipboard.readFiles();
    if (rawFiles.length) {
      const files = rawFiles.map(imagePath).filter(path => path !== undefined);
      if (!files.length) return;
      if (!ready()) return;
      const point = at ?? pastePoint();
      return await Kyanbasu.dropImages(files, point.x, point.y);
    }
    if (!ready()) return;
    const image = await clipboard.readImage();
    if (!ready()) return;
    if (image && /^data:image\/(png|jpeg);base64,/.test(image.url)) {
      if (at) await Kyanbasu.importImageAt(image.url, at.x, at.y);
      else await Kyanbasu.importImage(image.url);
    } else if (text) {
      const id = randomUUID();
      const camera = toolCamera();
      const x = at?.x ?? (camera.width / 2 - camera.x) / camera.zoom;
      const y = at?.y ?? (camera.height / 2 - camera.y) / camera.zoom;
      dispatch({ type: "create_node", id, node: { kind: "text", content: text, sizing: "auto_width", x, y } },
        { type: "set_selection", ids: [id] });
    }
  } catch (error) {
    report(String(error));
  }
}

export type TextStyle = Pick<Node, "font_size" | "font_weight" | "italic" | "underline" | "strikethrough" | "line_height" | "letter_spacing"> & { color?: string };

export function inlineShortcut(key: string) {
  if (!canEdit() || !inlineInput().id || inlineInput().composing || otherInputFocused()) return;
  dispatch({ type: "input", event: { type: "key", key, down: true, modifiers: { meta: true } } });
}
