import { effect } from "nsh";
import { Menu, pickSavePath } from "nsh/desktop";
import { Kyanbasu } from "kyanbasu-native";
import { canEdit, dispatch, docMeta, history, selection } from "./editor";
import { discardChanges, report } from "../ui/Controls";

async function file(action: "new" | "open" | "save" | "saveAs") {
  try {
    const doc = docMeta();
    if (action === "save" && doc.path) return dispatch({ type: "save" });
    if (action === "save" || action === "saveAs") {
      const path = await pickSavePath({
        fileName: doc.name + ".kyan",
        filters: [{ name: "Kyanbasu", extensions: ["kyan"] }],
      });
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

export function installMenu() {
  effect(() =>
    Menu.setApplicationMenu([
      { label: "Kyanbasu", submenu: [{ role: "about" }, { role: "hide" }, { role: "quit" }] },
      {
        label: "File",
        submenu: [
          { label: "New", shortcut: "cmd+n", disabled: !canEdit(), onSelect: () => file("new") },
          { label: "Open…", shortcut: "cmd+o", disabled: !canEdit(), onSelect: () => file("open") },
          { type: "separator" },
          { label: "Save", shortcut: "cmd+s", onSelect: () => file("save") },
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
          { role: "cut" },
          { role: "copy" },
          { role: "paste" },
          { role: "selectAll" },
        ],
      },
      {
        label: "Arrange",
        submenu: [
          {
            label: "Rotate 90° CW",
            disabled: !canEdit() || selection().length === 0,
            onSelect: () => dispatch({ type: "rotate_nodes", ids: selection(), by: 90 }),
          },
          {
            label: "Rotate 90° CCW",
            disabled: !canEdit() || selection().length === 0,
            onSelect: () => dispatch({ type: "rotate_nodes", ids: selection(), by: -90 }),
          },
        ],
      },
    ]),
  );
}
