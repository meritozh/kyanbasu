import { effect } from "nsh";
import { Menu, type MenuItem } from "nsh/desktop";
import { Kyanbasu } from "kyanbasu-native";
import { arrange, canEdit, canGroup, canUngroup, copyCanvas, dispatch, nodes, pasteCanvas, selection } from "./editor";
import { componentItems, stackingItems } from "./menu";

type Point = { x: number; y: number };

export function canvasMenu() {
  let pending: { hit: string | null; at: Point; page: Point } | undefined;
  function show() {
    // Selection and Inspector are published by the native session after dispatch.
    const ids = selection();
    const selected = nodes();
    if (!pending) return;
    const { hit, at, page } = pending;
    if (hit && (!ids.includes(hit) || !selected.some(node => node.id === hit))) return;
    pending = undefined;
    const disabled = !canEdit();
    const paste = { label: "Paste Here", disabled, onSelect: () => pasteCanvas(undefined, at) };
    const items: MenuItem[] = hit ? [
      { label: "Cut", disabled, onSelect: () => copyCanvas(true) },
      { label: "Copy", onSelect: () => copyCanvas(false) },
      paste,
      { label: "Duplicate", disabled, onSelect: () => arrange("duplicate_nodes") },
      { label: "Delete", disabled, onSelect: () => arrange("delete_nodes") },
      { label: "Z-Order", submenu: stackingItems(ids) },
      { label: "Group", disabled: !canGroup(), onSelect: () => arrange("group_nodes") },
      { label: "Ungroup", disabled: !canUngroup(), onSelect: () => arrange("ungroup_nodes") },
      ...componentItems(),
    ] : [paste];
    void Menu.popup(items, page);
  }
  effect(show);
  return ({ position, pagePosition }: { position: Point; pagePosition: Point }) => {
    const { hit, at } = Kyanbasu.canvasTarget(position.x, position.y) as { hit: string | null; at: Point };
    if (hit && !selection().includes(hit)) dispatch({ type: "set_selection", ids: [hit], mode: "replace" });
    pending = { hit, at, page: pagePosition };
    show();
  };
}
