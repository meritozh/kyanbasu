import { otherInputFocused, textInputFocused } from "./focus";
import { cancelInlineSelection } from "./inline";
import { computed, effect } from "nsh";
import { Menu, type MenuItem, pickSavePath } from "nsh/desktop";
import { Kyanbasu } from "kyanbasu-native";
import {
  toolCamera, canCombine, combine, createComponent, createInstance, detachInstance, eligibleComponent, goToMain, instanceTargets,
  resetOverrides, selectedInstances, selectedMain, canGoToMain,
  copyCanvas, pasteCanvas, chooseSvg, exportArtwork, chooseImage, applyPath, canApplyPath, pathActions, arrange, canEdit, canGroup, canUngroup, dispatch, inlineShortcut, inlineInput, docMeta, history, selection } from "./editor";
import { discardChanges, report } from "../ui/Controls";

export function saveOptions(name: string) {
  // The native save panel adds the selected filter's extension.
  return {
    fileName: name.replace(/(?:\.kyan)+$/i, "") || "Untitled",
    filters: [{ name: "Kyanbasu", extensions: ["kyan"] }],
  };
}

async function file(action: "new" | "open" | "save" | "saveAs") {
  try {
    const doc = docMeta();
    if (action === "save" && doc.path) return dispatch({ type: "save" });
    if (action === "save" || action === "saveAs") {
      const path = await pickSavePath(saveOptions(doc.name));
      if (path && doc.generation === docMeta().generation) dispatch({ type: "save", path });
      return;
    }
    const path = action === "open" ? await Kyanbasu.pickOpenPath() : null;
    if (action === "open" && !path) return;
    if (docMeta().dirty && !(await discardChanges())) return;
    if (doc.generation === docMeta().generation)
      dispatch(path ? { type: "open", path } : { type: "new_document" });
  } catch (error) {
    report(String(error));
  }
}

export function componentItems(): MenuItem[] {
  return [
    { label: "Create Component", shortcut: "alt+cmd+k", disabled: !canEdit() || !eligibleComponent(), onSelect: createComponent },
    { label: "Combine as Variants", disabled: !canEdit() || !canCombine(), onSelect: combine },
    { label: "Create Instance", disabled: !canEdit() || !selectedMain(), onSelect: () => createInstance() },
    { label: "Go to Main Component", disabled: !canGoToMain(), onSelect: goToMain },
    { label: "Detach Instance", disabled: !canEdit() || !selectedInstances().length, onSelect: () => detachInstance() },
    { label: "Reset Overrides", disabled: !canEdit() || !instanceTargets().length, onSelect: resetOverrides },
  ];
}

export function stackingItems(ids: string[]): MenuItem[] {
  return [
    ["Bring to Front", "bring_to_front", "alt+cmd+]"],
    ["Bring Forward", "bring_forward", "cmd+]"],
    ["Send Backward", "send_backward", "cmd+["],
    ["Send to Back", "send_to_back", "alt+cmd+["],
  ].map(([label, type, shortcut]) => ({
    label, shortcut, disabled: !canEdit() || !ids.length,
    onSelect: () => { if (canEdit()) dispatch({ type, ids }); },
  }));
}

export function installMenu() {
  // Pan and zoom publish the same signal. Rebuild the native menu only for option changes.
  const options = computed(() => toolCamera(), {
    equals: (a, b) => a.showRulers === b.showRulers && a.showLayoutGrids === b.showLayoutGrids &&
      a.snapping === b.snapping && a.smartGuides === b.smartGuides && a.snapGrids === b.snapGrids,
  });
  effect(() => Menu.setApplicationMenu(applicationMenu(selection, options())));
}

export function applicationMenu(selectedIds: () => string[], view = toolCamera()): MenuItem[] {
  function toggle(label: string, key: string, checked: boolean, shortcut?: string): MenuItem {
    return {
      label, checked, shortcut: textInputFocused() || inlineInput().id ? undefined : shortcut,
      onSelect: () => dispatch({ type: "set_view_options", [key]: !checked }),
    };
  }
  const disabled = !canEdit() || !selectedIds().length;
  const clipboard: MenuItem[] = textInputFocused() || inlineInput().id ? [
    { role: "cut" }, { role: "copy" }, { role: "paste" },
  ] : [
    { label: "Cut", shortcut: "cmd+x", disabled, onSelect: () => copyCanvas(true) },
    { label: "Copy", shortcut: "cmd+c", disabled, onSelect: () => copyCanvas(false) },
    { label: "Paste", shortcut: "cmd+v", disabled: !canEdit(), onSelect: () => pasteCanvas() },
    { label: "Duplicate", shortcut: "cmd+d", disabled, onSelect: () => transform("duplicate_nodes", {}) },
  ];
  const transform = (type: string, extra: Record<string, unknown>) => {
    if (canEdit()) dispatch({ type, ids: selectedIds(), ...extra });
  };
  return [
      { label: "Kyanbasu", submenu: [{ role: "about" }, { role: "hide" }, { role: "quit" }] },
      {
        label: "File",
        submenu: [
          { label: "New", shortcut: "cmd+n", disabled: !canEdit(), onSelect: () => file("new") },
          { label: "Open…", shortcut: "cmd+o", disabled: !canEdit(), onSelect: () => file("open") },
          { type: "separator" },
          { label: "Save", shortcut: "cmd+s", onSelect: () => file("save") },
          { label: "Export SVG…", onSelect: () => void exportArtwork() },
          { label: "Save As…", shortcut: "cmd+shift+s", onSelect: () => file("saveAs") },
        ],
      },
      {
        label: "Edit",
        submenu: [
          {
            label: "Undo",
            shortcut: "cmd+z",
            disabled: !canEdit() || !history().canUndo,
            onSelect: () => dispatch({ type: "undo" }),
          },
          {
            label: "Redo",
            shortcut: "cmd+shift+z",
            disabled: !canEdit() || !history().canRedo,
            onSelect: () => dispatch({ type: "redo" }),
          },
          { type: "separator" },
          ...clipboard,
          ...(inlineInput().id && !otherInputFocused() ? ["Bold", "Italic", "Underline"].map(label => ({
            label, shortcut: "cmd+" + label[0].toLowerCase(),
            disabled: !canEdit() || inlineInput().composing || inlineInput().anchor === inlineInput().caret,
            onSelect: () => inlineShortcut(label[0].toLowerCase()),
          })) : []),
          inlineInput().id && !otherInputFocused() ? {
            label: "Select All", shortcut: "cmd+a", disabled: !canEdit(),
            onSelect: () => {
              const { id, value } = inlineInput();
              if (!canEdit() || !id) return;
              cancelInlineSelection();
              Kyanbasu.textInput(id, { start: 0, end: value.length });
            },
          } : otherInputFocused() ? { role: "selectAll" } : { label: "Select All", disabled: !canEdit(), onSelect: () => dispatch({ type: "input", event: { type: "key", key: "a", down: true, modifiers: { meta: true } } }) },
        ],
      },
      {
        label: "View",
        submenu: [
          toggle("Rulers", "show_rulers", view.showRulers, "shift+r"),
          toggle("Layout Grids", "show_layout_grids", view.showLayoutGrids, "ctrl+g"),
          { type: "separator" },
          toggle("Snap to Geometry", "snapping", view.snapping),
          toggle("Smart Guides", "smart_guides", view.smartGuides),
          toggle("Snap to Grids", "snap_grids", view.snapGrids),
        ],
      },
      {
        label: "Insert",
        submenu: [
          { label: "SVG…", disabled: !canEdit(), onSelect: () => void chooseSvg() },
          { label: "Image…", disabled: !canEdit(), onSelect: () => void chooseImage() },
          { type: "separator" },
          ...componentItems(),
        ],
      },
      {
        label: "Arrange",
        submenu: [
          ...stackingItems(selectedIds()),
          { type: "separator" },
          ...pathActions.map((label) => ({ label, disabled: !canApplyPath(label), onSelect: () => applyPath(label) })),
          { type: "separator" },
          { label: "Group", shortcut: "cmd+g", disabled: !canGroup(), onSelect: () => arrange("group_nodes") },
          { label: "Ungroup", shortcut: "cmd+shift+g", disabled: !canUngroup(), onSelect: () => arrange("ungroup_nodes") },
          { type: "separator" },
          ...(["horizontal", "vertical"] as const).map((axis) => ({
            label: axis === "horizontal" ? "Flip Horizontal" : "Flip Vertical",
            shortcut: textInputFocused() || inlineInput().id ? undefined : axis === "horizontal" ? "shift+h" : "shift+v",
            disabled, onSelect: () => transform("flip_nodes", { axis }),
          })),
          ...(["left", "center", "right", "top", "middle", "bottom"] as const).map((align) => ({ label: "Align " + align, disabled: !canEdit() || !selectedIds().length, onSelect: () => transform("align_nodes", { align }) })),
          ...(["horizontal", "vertical"] as const).map((axis) => ({ label: "Distribute " + axis, disabled: !canEdit() || selectedIds().length < 3, onSelect: () => transform("distribute_nodes", { axis }) })),
          {
            label: "Rotate 90° CW",
            disabled: !canEdit() || selectedIds().length === 0,
            onSelect: () => transform("rotate_nodes", { by: 90 }),
          },
          {
            label: "Rotate 90° CCW",
            disabled: !canEdit() || selectedIds().length === 0,
            onSelect: () => transform("rotate_nodes", { by: -90 }),
          },
        ],
      },
  ];
}
