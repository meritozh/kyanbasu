import { inlineEvents, inlineRange, inlineRestore } from "./src/store/inline";
import { expect, open, test, type App } from "nsh/test";
import { Kyanbasu } from "kyanbasu-native";
import { applicationMenu, saveOptions } from "./src/store/menu";
import type { ImagePaint, Node } from "./src/store/editor";

function dispatch(...commands: object[]) {
  const result = Kyanbasu.dispatch(commands) as { message?: string };
  if (result.message) throw new Error(result.message);
}

const node = (id = "box") => Kyanbasu.node(id) as Node & { visible: boolean; locked: boolean };

async function change(app: App, label: string, value: string) {
  const field = "label:" + label;
  await app.clear(field);
  await app.type(field, value);
  await app.submit(field);
}

const strokeDefaults = { dash: [], dash_offset: 0, cap: "butt", join: "miter", miter_limit: 4 };

test("shell tools, layers, inspector and history", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 900 });
  await app.waitFor("Untitled");
  const canvas = app.layout("id:canvas");
  if (!canvas || canvas.hidden || canvas.width <= 0 || canvas.height <= 0)
    throw new Error("Canvas needs a visible drawing area");
  for (const tool of ["Frame", "Rectangle", "Ellipse", "Pen", "Text", "Hand", "Select"]) {
    await app.press("label:" + tool);
    await app.waitUntil(() => !!app.accessibility("label:" + tool)?.selected);
  }
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "art", node: { kind: "frame", name: "Artboard" } },
    {
      type: "create_node",
      id: "box",
      parent: "art",
      node: { kind: "rectangle", name: "Box", x: 12, width: 80 },
    },
    { type: "create_node", id: "dot", parent: "art", node: { kind: "ellipse", name: "Dot", x: 30 } },
  );
  await app.waitFor("label:Expand Artboard");
  await app.press("label:Expand Artboard");
  await app.waitFor("Box");
  await app.press("label:Box");
  await app.waitFor("label:X");
  expect(app.value("label:X")).toBe("12");
  expect(app.value("label:W")).toBe("80");
  expect(app.value("label:Rotation °")).toBe("0");
  await change(app, "Rotation °", "450");
  expect(node().rotation).toBe(90);
  await change(app, "X", "45");
  expect(node().x).toBe(45);
  await app.press("label:Undo");
  expect(node().x).toBe(12);
  await app.press("label:Redo");
  expect(node().x).toBe(45);
  await app.press("label:Hide Box");
  expect(node().visible).toBe(false);
  await app.keyboard.press("cmd+z");
  expect(node().visible).toBe(true);
  await app.keyboard.press("cmd+shift+z");
  expect(node().visible).toBe(false);
  await app.press("label:Show Box");
  await app.press("label:Lock Box");
  expect(node().locked).toBe(true);
  await app.press("label:Unlock Box");
  await app.press("label:Move up");
  expect(app.texts().indexOf("Box") < app.texts().indexOf("Dot")).toBe(true);
  await app.press("label:Move down");
  await app.press("label:Toggle selection Dot");
  await app.waitFor("2 selected");
  expect(app.value("label:X")).toBe("");
  await change(app, "X", "48");
  expect(node().x).toBe(48);
  expect(node("dot").x).toBe(48);
  await app.press("label:Undo");
  expect(node("dot").x).toBe(30);
  await app.press("label:Box");
  await change(app, "Name", "Tile");
  await app.waitFor("label:Hide Tile");
  await app.press("label:Collapse Artboard");
  await app.waitUntil(() => !app.shows("label:Hide Tile"));
  expect(app.dialogs()).toEqual([]);
});

test("paint, shadow, opacity gesture and text edits reach the session", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 960, colorScheme: "dark" });
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "box", node: { kind: "rectangle", name: "Card" } },
    { type: "create_node", id: "heading", node: { kind: "text", name: "Heading", content: "Welcome" } },
  );
  await app.waitFor("Card");
  await app.press("label:Card");
  await change(app, "Radius", "16");
  expect(node().corner_radius).toEqual([16, 16, 16, 16]);
  await app.drag("label:Scrub opacity", { x: -60 });
  expect(node().opacity).toBeLessThan(1);
  expect(Kyanbasu.scrubbing()).toBe(false);
  await app.press("label:Undo");
  expect(node().opacity).toBe(1);
  expect(node().corner_radius[0]).toBe(16);
  await change(app, "Color", "#ff1100");
  await app.press("label:Linear");
  await change(app, "End", "33aa55ee");
  expect(node().fills).toEqual([
    {
      type: "linear_gradient",
      from: [0, 0],
      to: [1, 1],
      stops: [
        { offset: 0, color: "#ff1100ff" },
        { offset: 1, color: "#33aa55ee" },
      ],
    },
  ]);
  await app.press("label:Solid");
  expect(node().fills[0]).toEqual({ type: "solid", color: "#ff1100ff" });
  await app.press("label:Add fill");
  expect(node().fills.length).toBe(2);
  await app.press("label:None >> nth=1");
  expect(node().fills).toEqual([{ type: "solid", color: "#ff1100ff" }]);
  await app.press("label:Add stroke");
  await change(app, "Stroke width", "4");
  await change(app, "Stroke color", "#ffee00");
  await app.press("label:Outside");
  expect(node().stroke).toEqual({ ...strokeDefaults, align: "outside", width: 4, paint: { type: "solid", color: "#ffee00ff" } });
  await app.press("label:Add Drop Shadow");
  await change(app, "Spread", "8");
  await app.press("label:Drop Shadow visible");
  expect(node().effects?.find((e) => e.kind === "drop_shadow")?.visible).toBe(false);
  const drop = node().effects?.find((e) => e.kind === "drop_shadow");
  expect(drop && "shadow" in drop && drop.shadow.spread).toBe(8);
  await app.press("label:Heading");
  await change(app, "Weight", "700");
  await change(app, "Size", "26");
  await app.press("label:Right");
  expect(node("heading").font_weight).toBe(700);
  expect(node("heading").font_size).toBe(26);
  expect(node("heading").align).toBe("right");
  await app.clear("label:Content");
  await app.type("label:Content", "キャンバス");
  await app.keyboard.press("tab");
  expect(node("heading").content).toBe("キャンバス");
  expect(app.dialogs()).toEqual([]);
});

test("Save As leaves the extension to the native file filter", () => {
  for (const name of ["Untitled", "Untitled.kyan", "Untitled.KYAN.kyan", ".kyan"]) {
    const options = saveOptions(name);
    expect(options.fileName + "." + options.filters[0].extensions[0]).toBe("Untitled.kyan");
  }
});

test("File menu shortcuts leave a cancelled document intact and New can discard", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 900 });
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "box", node: { kind: "rectangle", name: "Unsaved" } });
  await app.waitFor("Unsaved");
  app.onDialog((d) => (d.buttons.includes("OK") ? "OK" : "Cancel"));
  for (const shortcut of ["cmd+s", "cmd+shift+s", "cmd+o", "cmd+n"]) {
    await app.keyboard.press(shortcut);
    expect(node().name).toBe("Unsaved");
  }
  // nsh headless has no host file dialogs. All three commands reached
  // their picker and reported its rejection without mutating the document.
  expect(app.dialogs().length).toBe(4);
  for (const dialog of app.dialogs().slice(0, 3)) {
    expect(dialog.message).toContain("no file dialogs");
  }
  expect(app.dialogs()[3].title).toBe("Discard unsaved changes?");
  app.onDialog(() => "Discard");
  await app.keyboard.press("cmd+n");
  await app.waitUntil(() => !app.shows("Unsaved"));
  expect(node()).toBeNull();
  expect(app.enabled("label:Undo")).toBe(false);
});

test("a recycled row selects and edits its current node", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1100, height: 600 });
  dispatch({ type: "new_document" });
  dispatch(
    ...Array.from({ length: 120 }, (_, i) => ({
      type: "create_node",
      id: "r" + i,
      node: { kind: "rectangle", name: "Item " + i, x: i },
    })),
  );
  await app.waitFor("Item 119");
  await app.scroll("id:layers", 4000);
  await app.waitFor("Item 0");
  await app.press("label:Item 0");
  await app.waitFor("label:X");
  expect(app.value("label:X")).toBe("0");
  await app.press("label:Hide Item 0");
  expect(node("r0").visible).toBe(false);
  expect(node("r119").visible).toBe(true);
  dispatch({ type: "update_node", id: "r0", patch: { x: 123 } });
  await app.waitUntil(() => app.value("label:X") === "123");
  expect(app.shows("label:Show Item 0")).toBe(true);
});

test("one undo restores both stroke widths and keeps an intervening paint change", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 960 });
  dispatch({ type: "new_document" });
  const stroke = { ...strokeDefaults, paint: { type: "solid", color: "#111111ff" }, width: 1, align: "inside" };
  dispatch(
    { type: "create_node", id: "box", node: { kind: "rectangle", stroke } },
    { type: "create_node", id: "dot", node: { kind: "ellipse", stroke: { ...stroke, width: 2 } } },
    { type: "set_selection", ids: ["box", "dot"] },
  );
  await app.waitFor("label:Stroke width");
  await app.clear("label:Stroke width");
  await app.type("label:Stroke width", "7");
  const changed = { ...stroke, paint: { type: "solid", color: "#ff2233ff" }, align: "outside" };
  dispatch({ type: "update_node", id: "box", patch: { stroke: changed } });
  await app.submit("label:Stroke width");
  expect(node().stroke).toEqual({ ...changed, width: 7 });
  expect(node("dot").stroke?.width).toBe(7);
  await app.press("label:Undo");
  expect(node().stroke).toEqual(changed);
  expect(node("dot").stroke).toEqual({ ...stroke, width: 2 });
  await app.press("label:Undo");
  expect(node().stroke).toEqual(stroke);
  expect(app.dialogs()).toEqual([]);
});

// Headless nsh exposes application shortcuts, but only context menus support chooseMenuItem.
function chooseMenu(label: string, ids: string[]) {
  for (const menu of applicationMenu(() => ids)) {
    if (!("submenu" in menu)) continue;
    for (const item of menu.submenu ?? []) {
      if (item && "label" in item && item.label === label && item.onSelect && !item.disabled)
        return item.onSelect();
    }
  }
  throw new Error("Missing or disabled menu item " + label);
}

test("Flip shortcuts, Arrange menu and Inspector share selection and control", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 1200 });
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "box", node: { kind: "rectangle", name: "Flip test" } },
    { type: "set_selection", ids: ["box"] });
  await app.waitFor("label:Flip Horizontal");
  await app.waitUntil(() => app.value("label:Name") === "Flip test");
  for (const [label, shortcut, key] of [
    ["Flip Horizontal", "shift+h", "flip_x"], ["Flip Vertical", "shift+v", "flip_y"],
  ] as const) {
    await app.keyboard.press(shortcut);
    expect(node()[key]).toBe(true);
    chooseMenu(label, ["box"]);
    expect(!!node()[key]).toBe(false);
    await app.press("label:" + label);
    expect(node()[key]).toBe(true);
    await app.press("label:" + label);
  }
  expect(Kyanbasu.testAcquire("Flip")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Flip Horizontal", "Flip Vertical"]) expect(app.enabled("label:" + label)).toBe(false);
  await app.keyboard.press("shift+h");
  await app.keyboard.press("shift+v");
  expect(!!node().flip_x || !!node().flip_y).toBe(false);
  await app.press("label:Stop >> nth=0");
});

test("Arrange menu and Inspector act on the selection", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 960 });
  dispatch({ type: "new_document" });
  const ids = ["box", "dot", "end"];
  dispatch(...ids.map((id, i) => ({
    type: "create_node", id, node: { kind: "rectangle", name: id, x: i * i * 50, y: i * i * 50, width: 20, height: 20 },
  })));
  await app.waitFor("box");
  chooseMenu("Select All", []);
  await app.waitFor("3 selected");
  for (const menu of [false, true]) {
    for (const axis of ["horizontal", "vertical"]) {
      const label = "Distribute " + axis;
      if (menu) chooseMenu(label, ids);
      else await app.press("label:" + label);
      expect(node("dot")[axis === "horizontal" ? "x" : "y"]).toBe(100);
      dispatch({ type: "undo" });
    }
    for (const [i, align] of ["left", "center", "right", "top", "middle", "bottom"].entries()) {
      if (menu) chooseMenu("Align " + align, ids);
      else await app.press("label:" + align);
      expect(node("dot")[i < 3 ? "x" : "y"]).toBe((i % 3) * 100);
      dispatch({ type: "undo" });
    }
  }
  chooseMenu("Rotate 90° CW", ids);
  expect(node().rotation).toBe(90);
  chooseMenu("Rotate 90° CCW", ids);
  expect(node().rotation).toBe(0);
  expect(app.dialogs()).toEqual([]);
});

test("Inspector and cmd+g group editable members and ungroup only selected groups", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 960 });
  await app.waitFor("Untitled");
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "box", node: { kind: "rectangle", name: "Box" } },
    { type: "create_node", id: "art", node: { kind: "frame" } },
    { type: "create_node", id: "dot", parent: "art", node: { kind: "ellipse" } },
    { type: "create_node", id: "other", node: { kind: "rectangle", name: "Other" } },
    { type: "update_node", id: "art", patch: { locked: true } },
  );
  for (const shortcut of [false, true]) {
    dispatch({ type: "set_selection", ids: ["box", "art", "dot"] });
    await app.waitFor("label:Other");
    await app.waitFor("3 selected");
    expect(app.enabled("label:Ungroup")).toBe(false);
    if (shortcut) await app.keyboard.press("cmd+g");
    else await app.press("label:Group");
    expect(app.dialogs()).toEqual([]);
    await app.waitFor("label:Expand Group");
    const group = node().parent!;
    expect(node(group).kind).toBe("group");
    expect(node("art").parent).toBeNull();
    expect(node("dot").parent).toBe("art");
    expect(app.enabled("label:Ungroup")).toBe(true);
    await app.press("label:Expand Group");
    await app.waitFor("label:Box");
    await app.press("label:Toggle selection Other");
    await app.waitFor("2 selected");
    if (shortcut) await app.keyboard.press("cmd+shift+g");
    else await app.press("label:Ungroup");
    await app.waitUntil(() => !app.shows("label:Collapse Group"));
    expect(node().parent).toBeNull();
    expect(node(group)).toBeNull();
  }
  expect(app.dialogs()).toEqual([]);
});

test("agent control disables every Arrange action and Select All", async () => {
  const app = await open("./tests/MenuProbe.tsx", { platform: "macos" });
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "child", node: { kind: "rectangle" } },
    { type: "group_nodes", id: "group", ids: ["child"] },
    { type: "create_node", id: "a", node: { kind: "rectangle" } },
    { type: "create_node", id: "b", node: { kind: "rectangle" } },
    { type: "set_selection", ids: ["group", "a", "b"] },
  );
  await app.waitFor("editable 3");
  for (const disabled of [false, true]) {
    if (disabled) {
      expect(Kyanbasu.testAcquire("MenuProbe")).toBe(true);
      await app.waitFor("viewer 3");
    }
    await app.rightClick("id:probe");
    expect(app.menu()!.find((item) => item.label === "Insert > Image…")?.disabled).toBe(disabled);
    expect(app.menu()!.find(item => item.label === "Insert > SVG…")?.disabled).toBe(disabled);
    expect(app.menu()!.find(item => item.label === "File > Export SVG…")?.disabled).toBe(false);
    const actions = app.menu()!.filter(({ label }) => label.startsWith("Arrange > ") || label === "Edit > Select All");
    expect(actions.length).toBe(24);
    for (const item of actions) {
      const incompatible = pathLabels.some((name) => item.label === "Arrange > " + name);
      expect(item.disabled).toBe(disabled || incompatible);
    }
    await app.closeMenu();
  }
  Kyanbasu.stop();
  await app.waitFor("editable 3");
});

test("agent picker, read-only inspection and Stop with the panel hidden", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1120, height: 600 });
  await app.waitFor("label:Choose agent");
  await app.waitFor("Claude");
  expect(app.enabled("label:Send")).toBe(false);
  await app.press("label:Choose agent");
  await app.press("Codex");
  await app.waitUntil(() => app.shows("Codex") && !app.shows("Claude"));
  await app.type("label:Message", "Draft");
  expect(app.enabled("label:Send")).toBe(true);
  dispatch({ type: "new_document" });
  const ids = ["art", "group", "other"];
  dispatch(
    { type: "create_node", id: "child", node: { kind: "rectangle" } },
    { type: "group_nodes", id: "group", name: "Bundle", ids: ["child"] },
    { type: "create_node", id: "other", node: { kind: "rectangle" } },
    { type: "create_node", id: "art", node: { kind: "frame", name: "Page" } },
    { type: "create_node", id: "box", parent: "art", node: { kind: "rectangle", name: "Box", x: 12 } },
  );
  dispatch({ type: "set_selection", ids });
  await app.waitFor("label:Expand Page");
  await app.waitFor("3 selected");
  const actions = ["Group", "Ungroup", "Distribute horizontal", "Distribute vertical"];
  for (const label of actions) expect(app.enabled("label:" + label)).toBe(true);
  expect(Kyanbasu.testAcquire("Studio")).toBe(true);
  await app.waitFor("is working");
  expect(app.shows("Studio")).toBe(true);
  expect(app.enabled("label:Send")).toBe(false);
  for (const label of actions) expect(app.enabled("label:" + label)).toBe(false);
  const before = [...ids, "child"].map(node);
  await app.keyboard.press("cmd+g");
  expect([...ids, "child"].map(node)).toEqual(before);
  await app.press("label:Expand Page");
  await app.press("label:Box");
  await app.waitFor("label:X");
  expect(app.value("label:X")).toBe("12");
  for (const label of ["Frame", "Undo", "Rename layer", "Lock Box", "Hide Box", "Name", "X", "Rotation °",
    "Group", "Ungroup", "left", "center", "right", "top", "middle", "bottom",
    "Distribute horizontal", "Distribute vertical", "Scrub opacity", "Add fill", "Solid", "Add stroke", "Add Drop Shadow"]) {
    expect(app.enabled("label:" + label)).toBe(false);
  }
  app.onDialog(() => "OK");
  for (const shortcut of ["cmd+n", "cmd+o", "cmd+z", "cmd+g", "cmd+shift+g"]) await app.keyboard.press(shortcut);
  expect(app.dialogs()).toEqual([]);
  expect(node().parent).toBe("art");
  await app.keyboard.press("cmd+s");
  expect(app.dialogs().length).toBe(1);
  await app.press("label:Agent");
  await app.waitUntil(() => !app.shows("label:Message"));
  await app.press("label:Stop");
  await app.waitUntil(() => app.enabled("label:X"));
  expect(app.enabled("label:Frame")).toBe(true);
  await change(app, "X", "27");
  expect(node().x).toBe(27);
  await app.press("label:Agent");
  await app.waitFor("Codex");
  expect(app.value("label:Message")).toBe("Draft");
});

const pathLabels = ["Union", "Subtract", "Intersect", "Exclude", "Flatten"];
function shapePair() {
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "box", node: { kind: "rectangle", name: "Box" } },
    { type: "create_node", id: "other", node: { kind: "ellipse", x: 50, name: "Dot" } },
    { type: "set_selection", ids: ["box", "other"] },
  );
}

test("path Inspector, stroke patches and viewer controls", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 1600 });
  for (const label of pathLabels) {
    shapePair();
    await app.waitFor("2 selected");
    await app.press("label:" + label);
    await app.waitFor("label:Evenodd");
    if (label === "Flatten") {
      expect(node().kind).toBe("path");
      expect(node("other").kind).toBe("path");
    } else {
      expect(node()).toBe(null);
      expect(node("other")).toBe(null);
    }
  }
  await app.press("label:Evenodd");
  expect(node().fill_rule).toBe("evenodd");
  await app.press("label:Add stroke");
  await change(app, "Dash pattern", "6, 4 2 1");
  await change(app, "Dash offset", "-2");
  await change(app, "Miter limit", "7");
  await app.press("label:Round cap");
  await app.press("label:Bevel");
  for (const id of ["box", "other"]) {
    const s = node(id).stroke!;
    expect(s.dash).toEqual([6, 4, 2, 1]);
    expect(s.dash_offset).toBe(-2);
    expect(s.miter_limit).toBe(7);
    expect(s.cap).toBe("round");
    expect(s.join).toBe("bevel");
  }
  expect(Kyanbasu.testAcquire("Path viewer")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Pen", ...pathLabels, "Evenodd", "Nonzero", "Dash pattern", "Dash offset", "Miter limit",
    "Butt", "Round cap", "Square", "Miter", "Round join", "Bevel"]) {
    expect(app.enabled("label:" + label)).toBe(false);
  }
  Kyanbasu.stop();
  await app.waitUntil(() => app.enabled("label:Pen"));
});

test("Arrange path menu acts on unlocked shapes and disables during control", async () => {
  const app = await open("./tests/MenuProbe.tsx", { platform: "macos" });
  for (const label of pathLabels) {
    shapePair();
    await app.waitFor("editable 2");
    await app.rightClick("id:probe");
    await app.chooseMenuItem("Arrange > " + label);
    if (label === "Flatten") expect(node().kind).toBe("path");
    else await app.waitFor("editable 1");
  }
  shapePair();
  await app.waitFor("editable 2");
  expect(Kyanbasu.testAcquire("Path menu")).toBe(true);
  await app.waitFor("viewer 2");
  await app.rightClick("id:probe");
  for (const label of pathLabels) {
    expect(app.menu()!.find((item) => item.label === "Arrange > " + label)?.disabled).toBe(true);
  }
  await app.closeMenu();
  Kyanbasu.stop();
  await app.waitFor("editable 2");
});

test("inline native input groups typing, preedit, blur, Escape and takeover", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 900 });
  await app.waitFor("Untitled");
  const sink = "id:inline-sink";
  const begin = async () => {
    dispatch({ type: "input", event: { type: "pointer_down", x: 10, y: 9, clicks: 2 } });
    await app.waitFor(sink);
  };
  const closed = () => app.waitUntil(() => !app.layout(sink));
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "ime", node: { kind: "text", content: "" } });
  dispatch({ type: "begin_text_edit", id: "ime" });
  await app.waitFor(sink);
  await app.type(sink, "abc");
  expect(node("ime").content).toBe("abc");
  await app.keyboard.press("backspace");
  await app.waitUntil(() => node("ime").content === "ab");
  for (const [mark, value] of [["に", "日"], ["ni", "你"]]) {
    await app.compose(sink, mark);
    expect(Kyanbasu.testAcquire("Busy")).toBe(false);
    await app.compose(sink, "");
    await app.type(sink, value);
  }
  await app.waitUntil(() => node("ime").content === "ab日你");
  await app.compose(sink, "未");
  await app.press("label:Select");
  await closed();
  expect(node("ime").content).toBe("ab日你");
  await begin();
  await app.keyboard.press("cmd+a");
  await app.keyboard.press("x");
  expect(node("ime").content).toBe("x");
  await app.keyboard.press("escape");
  await closed();
  expect(node("ime").content).toBe("ab日你");
  await begin();
  expect(Kyanbasu.testAcquire("Viewer")).toBe(true);
  await closed();
  dispatch({ type: "input", event: { type: "pointer_down", x: 10, y: 9, clicks: 2 } });
  await closed();
  expect(Kyanbasu.textInput("ime", { value: "blocked" })).toBe(false);
  expect(node("ime").content).toBe("ab日你");
  Kyanbasu.stop();
});

test("inline preedit keeps its committed range and switching nodes rebinds the sink", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 900 });
  await app.waitFor("Untitled");
  const sink = "id:inline-sink";
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "first", node: { kind: "text", content: "hello" } },
    { type: "create_node", id: "second", node: { kind: "text", x: 200, content: "" } },
    { type: "begin_text_edit", id: "first" },
    { type: "set_text_selection", anchor: 0, caret: 0 },
  );
  await app.waitFor(sink);
  await app.compose(sink, "にほん");
  expect(Kyanbasu.textInput("first", { start: 3, end: 3 })).toBe(false);
  await app.compose(sink, "");
  await app.type(sink, "日本");
  await app.waitUntil(() => node("first").content === "日本hello");

  const x = app.layout(sink)?.x;
  dispatch({ type: "begin_text_edit", id: "second" });
  await app.waitUntil(() => !!app.layout(sink) && app.layout(sink)?.x !== x);
  expect(Kyanbasu.textInput("first", { commit: true })).toBe(false);
  await app.type(sink, "b");
  await app.waitUntil(() => node("second").content === "b");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.layout(sink));
  expect(node("second").content).toBe("");
  expect(node("first").content).toBe("日本hello");
});

test("Insert Image creates and selects an undoable rectangle", async () => {
  const app = await open("./tests/MenuProbe.tsx", { platform: "macos" });
  dispatch({ type: "new_document" });
  await app.waitFor("editable 0");
  await app.rightClick("id:probe");
  await app.chooseMenuItem("Insert > Image…");
  await app.waitFor("editable 1");
  await app.waitFor("image");
  dispatch({ type: "undo" });
  await app.waitFor("editable 0");
  expect(Kyanbasu.testAcquire("Insert menu")).toBe(true);
  await app.waitFor("viewer 0");
  await app.rightClick("id:probe");
  expect(app.menu()!.find((item) => item.label === "Insert > Image…")?.disabled).toBe(true);
  await app.closeMenu();
  Kyanbasu.stop();
  await app.waitFor("editable 0");
});

test("async image import and replacement preserve scale, opacity, undo and control", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 1600 });
  dispatch({ type: "new_document" });
  const path = (await Kyanbasu.pickImagePath())!;
  const id = await Kyanbasu.importImage(path.replace("quadrants.png", "red.jpg"));
  const paint = () => node(id).fills[0] as ImagePaint;
  const original = paint().image;
  const quadrantsHash = "sha256:949090c77ef9c8e2ebc277a412a25a74a9626837d025d0cd72d743d78c311b83";
  await app.waitFor("label:Replace Image…");
  for (const mode of ["Fit", "Crop", "Fill", "Tile"]) {
    await app.press("label:" + mode);
    expect(paint().scale_mode).toBe(mode.toLowerCase());
  }
  await change(app, "Image opacity %", "50");
  expect(paint().opacity).toBe(0.5);
  await app.press("label:Replace Image…");
  await app.waitUntil(() => paint().image !== original);
  expect(paint().image).toBe(quadrantsHash);
  expect(paint().scale_mode).toBe("tile");
  expect(paint().opacity).toBe(0.5);
  await app.press("label:Undo");
  expect(paint().image).toBe(original);
  expect(Kyanbasu.testAcquire("Image test")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Replace Image…", "Fill", "Fit", "Crop", "Tile", "Image opacity %"])
    expect(app.enabled("label:" + label)).toBe(false);
  await app.press("label:Stop >> nth=0");
  await app.waitUntil(() => app.enabled("label:Solid"));
  await app.press("label:Solid");
  expect(node(id).fills[0].type).toBe("solid");
  await app.press("label:Image…");
  await app.waitFor("label:Replace Image…");
  expect(paint().image).toBe(quadrantsHash);
});

test("blur controls, text and path shadows, and group limits", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 1800 });
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "box", node: { kind: "text", content: "Hello" } },
    { type: "create_node", id: "shape", node: { kind: "rectangle" } },
    { type: "set_selection", ids: ["box"] },
  );
  await app.waitFor("label:Content");
  await app.press("label:Add Drop Shadow");
  expect(node().effects?.find((e) => e.kind === "drop_shadow")?.visible).toBe(true);
  for (const [label, field] of [["Layer Blur", "layer_blur"], ["Background Blur", "background_blur"]] as const) {
    await app.press("label:Add " + label);
    await change(app, label + " radius", "256");
    await app.press("label:" + label + " visible");
    const effect = () => node().effects?.find((e) => e.kind === field);
    const changed = effect();
    expect(changed?.visible).toBe(false);
    expect(changed && "blur" in changed && changed.blur.radius).toBe(256);
    await app.press("label:Remove " + label);
    expect(!!effect()).toBe(false);
    await app.press("label:Undo");
    expect(effect()).toEqual(changed);
  }
  expect(Kyanbasu.testAcquire("Effects test")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Drop Shadow visible", "Shadow color", "Shadow X", "Shadow Y", "Blur", "Spread", "Image…",
    "Remove Layer Blur", "Layer Blur visible", "Layer Blur radius",
    "Remove Background Blur", "Background Blur visible", "Background Blur radius"])
    expect(app.enabled("label:" + label)).toBe(false);
  await app.press("label:Stop >> nth=0");
  dispatch({ type: "set_selection", ids: ["shape"] });
  await app.waitUntil(() => app.enabled("label:Flatten"));
  await app.press("label:Flatten");
  await app.waitFor("label:Evenodd");
  await app.press("label:Add Drop Shadow");
  expect(node("shape").effects?.find((e) => e.kind === "drop_shadow")?.visible).toBe(true);
  expect(Kyanbasu.testAcquire("Path effects")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Drop Shadow visible", "Add Layer Blur", "Add Background Blur"])
    expect(app.enabled("label:" + label)).toBe(false);
  await app.press("label:Stop >> nth=0");
  dispatch({ type: "group_nodes", id: "group", ids: ["shape"] }, { type: "set_selection", ids: ["group"] });
  await app.waitUntil(() => !app.shows("label:Evenodd"));
  expect(app.shows("label:Add Drop Shadow")).toBe(false);
  expect(app.shows("label:Add Background Blur")).toBe(false);
  await app.press("label:Add Layer Blur");
  expect(node("group").effects?.find((e) => e.kind === "layer_blur")?.visible).toBe(true);
});

test("Auto Layout frame, flow child limits and viewer controls", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 2000 });
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "art", node: { kind: "frame", width: 300, height: 200 } },
    { type: "create_node", id: "box", parent: "art", node: { kind: "rectangle" } },
    { type: "set_selection", ids: ["art"] },
  );
  await app.waitFor("label:Add Auto Layout");
  await app.press("label:Add Auto Layout");
  await app.waitFor("label:Vertical");
  await app.press("label:Vertical");
  await change(app, "Gap", "12");
  await change(app, "T", "8");
  await app.press("label:Space Between");
  await app.press("label:Center >> nth=1");
  await app.press("label:Wrap");
  await change(app, "Counter Gap", "4");
  expect(node("art").layout).toEqual({
    direction: "vertical", gap: 12, padding: [8, 0, 0, 0], primary_align: "space_between",
    counter_align: "center", wrap: true, counter_gap: 4,
  });
  await app.press("label:Hug >> nth=0");
  expect(node("art").layout_sizing?.horizontal).toBe("hug");
  expect(Kyanbasu.testAcquire("Frame layout")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Remove Auto Layout", "Horizontal", "Gap", "T", "Space Between", "Wrap", "Counter Gap"])
    expect(app.enabled("label:" + label)).toBe(false);
  await app.press("label:Stop >> nth=0");
  dispatch({ type: "set_selection", ids: ["box"] });
  await app.waitFor("label:Absolute");
  expect(app.enabled("label:Horizontal · Start ▾")).toBe(false);
  expect(app.shows("Auto Layout controls flow children. Choose Absolute to use constraints.")).toBe(true);
  expect(app.shows("label:Hug")).toBe(false);
  expect(app.enabled("label:X")).toBe(false);
  expect(app.enabled("label:Y")).toBe(false);
  await app.press("label:Fill >> nth=1");
  expect(node().layout_sizing?.vertical).toBe("fill");
  await app.press("label:Absolute");
  expect(node().layout_positioning).toBe("absolute");
  await app.press("label:Horizontal · Start ▾");
  await app.press("label:Horizontal Both");
  await app.press("label:Vertical · Start ▾");
  await app.press("label:Vertical Scale");
  expect(node().constraints).toEqual({ horizontal: "both", vertical: "scale" });
  expect(app.enabled("label:X")).toBe(true);
  await change(app, "Min Width", "10");
  await change(app, "Max Height", "90");
  expect(node().min_width).toBe(10);
  expect(node().max_height).toBe(90);
  expect(Kyanbasu.testAcquire("Child sizing")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Horizontal · Both ▾", "Vertical · Scale ▾", "Auto", "Absolute", "Fixed >> nth=0", "Fill >> nth=1", "Min Width", "Max Height"])
    expect(app.enabled("label:" + label)).toBe(false);
  await app.press("label:Stop >> nth=0");
  dispatch({ type: "set_selection", ids: ["art"] });
  await app.waitFor("label:Remove Auto Layout");
  await app.press("label:Remove Auto Layout");
  expect(!!node("art").layout).toBe(false);
});

test("Components shortcut, main description, Layers and centered sidebar insertion", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 1200 });
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "art", node: { kind: "frame", name: "Card", width: 100, height: 60 } },
    { type: "create_node", parent: "art", id: "box", node: { kind: "rectangle", name: "Tile" } },
    { type: "set_selection", ids: ["art"] },
  );
  await app.waitFor("label:Create Component");
  await app.waitFor("label:Expand Card");
  await app.waitUntil(() => app.value("label:Name") === "Card");
  await app.keyboard.press("alt+cmd+k");
  await app.waitFor("Main Component");
  await change(app, "Description", "Reusable");
  expect(node("art").component).toEqual({ description: "Reusable" });
  await app.press("label:Expand Card");
  await app.waitFor("label:Tile");
  await app.press("label:Collapse Card");
  await app.press("label:Collapse Components");
  await app.waitUntil(() => !app.shows("label:Insert"));
  await app.press("label:Expand Components");
  await app.waitFor("label:Insert");
  dispatch({ type: "set_viewport_size", width: 800, height: 600 }, { type: "set_camera", x: 20, y: 40, zoom: 2 });
  await app.waitFor("200%");
  await app.press("label:Insert");
  await app.waitFor("label:Detach");
  await app.waitUntil(() => app.value("label:X") === "140");
  expect(app.value("label:Y")).toBe("100");
  await app.press("label:Expand Card >> nth=0");
  await app.waitFor("label:Tile");
  await app.press("label:Tile");
  await app.waitFor("label:Go to Main");
  await change(app, "X", "12");
  await app.press("label:Reset Overrides");
  await app.waitUntil(() => app.value("label:X") === "0");
  expect(Kyanbasu.testAcquire("Components")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Detach", "Reset Overrides", "Insert"]) expect(app.enabled("label:" + label)).toBe(false);
  expect(app.enabled("label:Go to Main")).toBe(true);
  await app.press("label:Go to Main");
  await app.waitFor("Main Component");
  for (const label of ["Description", "Create Instance"]) expect(app.enabled("label:" + label)).toBe(false);
  await app.press("label:Stop >> nth=0");
  await app.waitUntil(() => app.enabled("label:Create Instance"));
  await app.press("label:Create Instance");
  await app.waitFor("label:Detach");
  await app.press("label:Detach");
  await app.waitFor("label:Add Auto Layout");
  expect(app.shows("label:Go to Main")).toBe(false);
  expect(app.dialogs()).toEqual([]);
});

test("Components Inspector promotion and collapsed definitions", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 1100 });
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "parent", node: { kind: "frame", name: "Page" } },
    { type: "create_node", id: "box", parent: "parent", node: { kind: "rectangle" } },
    { type: "set_selection", ids: ["box"] },
  );
  await app.waitFor("label:Expand Page");
  await app.waitFor("label:Create Component");
  expect(Kyanbasu.testAcquire("Component promotion")).toBe(true);
  await app.waitFor("is working");
  expect(app.enabled("label:Create Component")).toBe(false);
  await app.press("label:Stop >> nth=0");
  await app.waitUntil(() => app.enabled("label:Create Component"));
  await app.press("label:Create Component");
  await app.waitFor("Main Component");
  expect(node(node().parent!).parent).toBe("parent");
  await app.waitFor("label:Expand Page");
  await app.press("label:Insert");
  await app.waitFor("label:Detach");
  expect(app.dialogs()).toEqual([]);
});

test("Components Inspector edits and promotes a standalone instance", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 1100 });
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "main", node: { kind: "frame" } },
    { type: "create_component", ids: ["main"] },
    { type: "create_instance", component: "main", id: "copy", x: 20, y: 30 },
    { type: "set_selection", ids: ["copy"] },
  );
  await app.waitFor("label:Radius");
  await change(app, "Radius", "12");
  expect(node("copy").corner_radius).toEqual([12, 12, 12, 12]);
  await app.press("label:Add Auto Layout");
  await app.waitFor("label:Remove Auto Layout");
  expect(node("copy").layout?.direction).toBe("horizontal");
  expect(!!node("main").layout).toBe(false);
  await app.press("label:Create Component");
  await app.waitFor("Main Component");
  expect(node("copy").kind).toBe("instance");
  expect(!!node(node("copy").parent!).component).toBe(true);
});

test("Components menu separates viewer navigation from edits", async () => {
  const app = await open("./tests/MenuProbe.tsx", { platform: "macos" });
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "main", node: { kind: "frame" } },
    { type: "create_node", id: "box", parent: "main", node: { kind: "rectangle" } },
    { type: "create_component", ids: ["main"] },
    { type: "create_instance", component: "main", id: "copy", x: 20, y: 30 },
    { type: "set_selection", ids: ["copy"] },
  );
  await app.waitFor("editable 1");
  for (const viewer of [false, true]) {
    if (viewer) {
      expect(Kyanbasu.testAcquire("Component menu")).toBe(true);
      await app.waitFor("viewer 1");
    }
    await app.rightClick("id:probe");
    const disabled = (label: string) => app.menu()!.find((item) => item.label === "Insert > " + label)?.disabled;
    expect(disabled("Go to Main Component")).toBe(false);
    expect(disabled("Reset Overrides")).toBe(viewer);
    expect(disabled("Detach Instance")).toBe(viewer);
    expect(disabled("Create Instance")).toBe(true);
    expect(disabled("Create Component")).toBe(viewer);
    await app.closeMenu();
  }
  Kyanbasu.stop();
  await app.waitFor("editable 1");
});

test("Edit Select All targets the active inline text", async () => {
  const app = await open("./tests/MenuProbe.tsx", { platform: "macos" });
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "inline", node: { kind: "text", content: "abc" } });
  dispatch({ type: "begin_text_edit", id: "inline" });
  await app.waitFor("editable 0");
  await app.waitFor("label:Queue caret");
  await app.press("label:Queue caret");
  await app.rightClick("id:probe");
  await app.chooseMenuItem("Edit > Select All");
  await app.waitFor("range 0-3");
  await app.press("label:Flush caret");
  await app.waitFor("flushed");
  await app.waitFor("range 0-3");
  dispatch({ type: "end_text_edit", commit: true });
});

test("marked selection and implicit blur commits stay out of inline text", () => {
  const frames: Array<(time: number) => void> = [];
  const sent: object[] = [];
  const events = inlineEvents(e => sent.push(e), cb => frames.push(cb));
  events.select(1, 1);
  events.compose("ni");
  frames.shift()!(0);
  expect(sent).toEqual([{ text: "ni" }]);
  events.input("nihello", "hello", 0, 0);
  events.compose("");
  events.cancel();
  frames.shift()!(0);
  expect(sent).toEqual([{ text: "ni" }, { text: "" }]);
  events.compose("ni");
  events.input("你hello", "hello", 0, 0);
  expect(sent.at(-1)).toEqual({ value: "你hello" });
});

test("same-frame backspace uses the latest inline selection exactly once", () => {
  const frames: Array<(time: number) => void> = [];
  const sent: object[] = [];
  const events = inlineEvents(e => sent.push(e), cb => frames.push(cb));
  events.select(3, 3);
  events.select(2, 2);
  events.input("hllo", "hello", 5, 5);
  expect(sent).toEqual([{ start: 2, end: 2 }, { value: "hllo" }]);
  frames.forEach(cb => cb(0));
  expect(sent.length).toBe(2);
});

test("AppKit can report the post-insertion caret before the value", () => {
  const sent: object[] = [];
  const events = inlineEvents(e => sent.push(e), () => 0);
  events.select(2, 2);
  events.input("hxllo", "hllo", 1, 1);
  expect(sent).toEqual([{ value: "hxllo" }, { start: 2, end: 2 }]);
});

test("Pages CRUD, background, same-revision layers and viewer controls", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 900 });
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "box", node: { kind: "rectangle", name: "First layer" } },
    { type: "set_selection", ids: ["box"] });
  await app.waitFor("label:First layer");
  expect(app.enabled("label:Delete Page 1")).toBe(false);
  await app.press("label:Collapse Pages");
  await app.waitUntil(() => !app.shows("label:Page 1"));
  await app.press("label:Expand Pages");
  await app.press("label:Add page");
  await app.waitFor("label:Background");
  expect(app.accessibility("label:Page 2")?.selected).toBe(true);
  expect(app.shows("label:First layer")).toBe(false);
  await change(app, "Background", "#123456");
  await app.waitUntil(() => app.value("label:Background") === "#123456ff");
  await app.press("label:Rename Page 2");
  await change(app, "Page name", "Details");
  await app.waitFor("label:Move up Details");
  await app.press("label:Move up Details");
  await app.waitUntil(() => !app.enabled("label:Move up Details"));
  await app.press("label:Move down Details");
  await app.waitUntil(() => !app.enabled("label:Move down Details"));
  await app.press("label:Duplicate Details");
  await app.waitFor("label:Delete Details copy");
  await app.press("label:Delete Details copy");
  await app.waitUntil(() => !app.shows("label:Details copy"));
  await app.press("label:Page 1");
  await app.waitFor("label:First layer");
  await app.waitUntil(() => app.value("label:Name") === "First layer");
  await app.press("label:Details");
  await app.waitFor("label:Background");
  expect(app.value("label:Background")).toBe("#123456ff");
  expect(app.shows("label:First layer")).toBe(false);
  expect(Kyanbasu.testAcquire("Pages")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Page 1", "Add page", "Rename Details", "Duplicate Details", "Delete Details",
    "Move up Details", "Move down Page 1", "Background"]) expect(app.enabled("label:" + label)).toBe(false);
  Kyanbasu.stop();
});

test("Pages show the blocking instance and gate cross-page Go to Main", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 900 });
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "main", node: { kind: "frame", name: "Card" } },
    { type: "create_component", ids: ["main"] },
    { type: "create_page", id: "details" },
    { type: "set_active_page", id: "details" },
    { type: "create_instance", component: "main", id: "copy", x: 10, y: 20 },
    { type: "set_selection", ids: ["copy"] },
  );
  await app.waitFor("label:Go to Main");
  await app.press("label:Collapse Pages");
  await app.waitFor("Page 1");
  await app.press("label:Expand Pages");
  await app.press("label:Delete Page 1");
  await app.waitFor("detach or delete instance copy on page details before deleting main");
  expect(app.shows("label:Page 1")).toBe(true);
  expect(Kyanbasu.testAcquire("Cross-page")).toBe(true);
  await app.waitFor("is working");
  expect(app.enabled("label:Go to Main")).toBe(false);
  Kyanbasu.stop();
  await app.waitUntil(() => app.enabled("label:Go to Main"));
  await app.press("label:Go to Main");
  await app.waitFor("Main Component");
  expect(app.accessibility("label:Page 1")?.selected).toBe(true);
});

test("clipboard canvas shortcuts copy tagged JSON, paste, cut and undo", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 900 });
  app.onDialog(d => { throw new Error(JSON.stringify(d)); });
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "box", node: { kind: "rectangle", x: 20, name: "Sample" } },
    { type: "set_selection", ids: ["box"] });
  await app.waitFor("label:Sample");
  await app.waitFor("label:X");
  await app.keyboard.press("cmd+c");
  await app.waitUntil(() => !!app.clipboard()?.startsWith("KYAN/1 "));
  expect(JSON.parse(app.clipboard()!.slice(7)).roots).toEqual(["box"]);
  await app.keyboard.press("cmd+v");
  await app.waitUntil(() => app.value("label:X") === "36");
  await app.keyboard.press("cmd+x");
  await app.waitUntil(() => !Kyanbasu.node("n1"));
  expect(!!node()).toBe(true);
  dispatch({ type: "undo" });
  expect(node("n1").x).toBe(36);
});

test("clipboard plain text creates auto width text and stale cuts preserve nodes", async () => {
  const app = await open("./tests/MenuProbe.tsx", { platform: "macos", width: 1280, height: 900, clipboard: "Hello clipboard" });
  app.onDialog(() => "OK");
  dispatch({ type: "new_document" });
  await app.waitFor("editable 0");
  expect(app.clipboard()).toBe("Hello clipboard");
  // Simulate Finder representations unavailable in the headless host.
  await app.press("label:Paste PDF");
  await app.waitFor("file ignored");
  expect(!!Kyanbasu.node("n1")).toBe(false);
  await app.waitFor("editable 0");
  await app.press("label:Paste text only");
  await app.waitFor("editable 1");
  await app.press("label:Refused cut");
  await app.waitUntil(() => app.dialogs().some(d => d.message?.includes("Clipboard write failed") === true));
  await app.waitFor("editable 1");
  await app.rightClick("id:probe");
  await app.chooseMenuItem("Edit > Copy");
  await app.waitUntil(() => !!app.clipboard()?.startsWith("KYAN/1 "));
  const text = JSON.parse(app.clipboard()!.slice(7)).nodes[0];
  expect(text.kind).toBe("text");
  expect(text.content).toBe("Hello clipboard");
  expect(text.sizing).toBe("auto_width");
  const { rev } = Kyanbasu.copyNodes([text.id]) as { rev: string };
  dispatch({ type: "set_selection", ids: [] });
  let rejected = false;
  try { Kyanbasu.finishCut([text.id], rev); } catch { rejected = true; }
  expect(rejected).toBe(true);
  expect(node(text.id).content).toBe("Hello clipboard");
});

test("clipboard viewer disables every canvas action", async () => {
  const app = await open("./tests/MenuProbe.tsx", { platform: "macos" });
  app.onDialog(d => { throw new Error(JSON.stringify(d)); });
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "box", node: { kind: "rectangle" } },
    { type: "set_selection", ids: ["box"] });
  await app.waitFor("editable 1");
  expect(Kyanbasu.testAcquire("clipboard")).toBe(true);
  await app.waitFor("viewer 1");
  await app.rightClick("id:probe");
  for (const action of ["Cut", "Copy", "Paste", "Duplicate"])
    expect(app.menu()!.find(item => item.label === "Edit > " + action)?.disabled).toBe(true);
  await app.closeMenu();
  Kyanbasu.stop();
  await app.waitFor("editable 1");
});

test("clipboard focus routes Edit to native Inspector and inline inputs", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 900, clipboard: "original" });
  app.onDialog(d => { throw new Error(JSON.stringify(d)); });
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "box", node: { kind: "text", name: "Focus sample", content: "hello" } },
    { type: "set_selection", ids: ["box"] });
  await app.waitFor("label:Focus sample");
  await app.waitFor("label:X");
  await app.type("label:X", "5");
  await app.keyboard.press("cmd+c");
  expect(!!app.clipboard()?.startsWith("KYAN/1 ")).toBe(false);
  await app.press("label:Select");
  dispatch({ type: "begin_text_edit", id: "box" });
  await app.waitFor("id:inline-sink");
  await app.type("id:inline-sink", "typed");
  await app.keyboard.press("cmd+c");
  expect(!!app.clipboard()?.startsWith("KYAN/1 ")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.layout("id:inline-sink"));
  await app.keyboard.press("cmd+c");
  await app.waitUntil(() => !!app.clipboard()?.startsWith("KYAN/1 "));
});

test("desktop canvas context promotes the hit, preserves multi-selection and gates viewer edits", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 900 });
  app.onDialog(d => { throw new Error(JSON.stringify(d)); });
  dispatch({ type: "new_document" });
  dispatch(...["under", "over"].map(id => ({ type: "create_node", id,
    node: { kind: "rectangle", name: id, width: 1000, height: 1000 } })),
    { type: "set_selection", ids: ["under"] }, { type: "set_camera", x: 20, y: 40, zoom: 2 });
  await app.waitFor("200%");
  const canvas = app.layout("id:canvas")!;
  await app.rightClick("id:canvas");
  await app.waitUntil(() => !!app.menu());
  expect(app.value("label:Name")).toBe("over");
  await app.chooseMenuItem("Z-Order > Send to Back");
  await app.rightClick("id:canvas");
  await app.waitUntil(() => !!app.menu());
  await app.chooseMenuItem("Copy");
  await app.waitUntil(() => !!app.clipboard()?.startsWith("KYAN/1 "));
  expect(JSON.parse(app.clipboard()!.slice(7)).roots).toEqual(["under"]);
  await app.rightClick("id:canvas");
  await app.chooseMenuItem("Paste Here");
  await app.waitUntil(() => !!Kyanbasu.node("n1"));
  expect(node("n1").x).toBe((canvas.width / 2 - 20) / 2);
  expect(node("n1").y).toBe((canvas.height / 2 - 40) / 2);
  dispatch({ type: "undo" });
  dispatch({ type: "set_selection", ids: ["under", "over"] });
  expect(Kyanbasu.testAcquire("Context")).toBe(true);
  await app.waitFor("is working");
  await app.rightClick("id:canvas");
  for (const label of ["Cut", "Paste Here", "Delete", "Duplicate", "Z-Order > Bring Forward", "Group", "Create Component"])
    expect(app.menu()!.find(item => item.label === label)?.disabled).toBe(true);
  await app.chooseMenuItem("Copy");
  await app.waitUntil(() => JSON.parse(app.clipboard()!.slice(7)).roots.length === 2);
  Kyanbasu.stop();
});

test("desktop canvas drops convert window points and stagger valid images in one edit", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 900 });
  app.onDialog(d => { throw new Error(JSON.stringify(d)); });
  dispatch({ type: "new_document" });
  dispatch({ type: "set_camera", x: 20, y: 40, zoom: 2 });
  await app.waitFor("200%");
  const canvas = app.layout("id:canvas")!;
  const path = (await Kyanbasu.pickImagePath())!;
  const png = "file://" + path;
  await app.dropFiles("id:canvas", ["file://remote" + path, "https://host/a.jpg", png,
    "file:///bad%GG.png", "file:///missing.png", png.replace("quadrants.png", "red.jpg"), png.replace("quadrants.png", "drop.svg")]);
  await app.waitUntil(() => app.shows("label:X"));
  await app.keyboard.press("cmd+c");
  await app.waitUntil(() => !!app.clipboard()?.startsWith("KYAN/1 "));
  const dropped = JSON.parse(app.clipboard()!.slice(7)).roots as string[];
  expect(dropped.length).toBe(3);
  expect(node(dropped[2]).kind).toBe("frame");
  for (const [index, id] of dropped.entries()) {
    expect(node(id).x).toBe((canvas.width / 2 - 20) / 2 + index * 24);
    expect(node(id).y).toBe((canvas.height / 2 - 40) / 2 + index * 24);
  }
  dispatch({ type: "undo" });
  for (const id of dropped) expect(!!Kyanbasu.node(id)).toBe(false);
  expect(Kyanbasu.testAcquire("Drop")).toBe(true);
  await app.waitFor("is working");
  await app.dropFiles("id:canvas", [png]);
  Kyanbasu.stop();
  await app.waitUntil(() => !app.shows("is working"));
  dispatch({ type: "redo" });
  for (const id of dropped) expect(!!Kyanbasu.node(id)).toBe(true);
});

test("effect rows keep IDs through edits, reorder, visibility and undo", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 1800 });
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "box", node: { kind: "rectangle" } },
    { type: "set_selection", ids: ["box"] });
  await app.waitFor("label:Normal ▾");
  await app.press("label:Normal ▾");
  expect(app.shows("label:Pass Through")).toBe(false);
  await app.press("label:Soft Light");
  expect(node().blend_mode).toBe("soft_light");
  await app.press("label:Add Inner Shadow");
  await change(app, "Shadow X", "-9");
  const inner = node().effects?.[0];
  expect(inner && "shadow" in inner && inner.shadow.x).toBe(-9);
  await app.press("label:Add Drop Shadow");
  const drop = node().effects?.[1];
  await app.press("label:Move Inner Shadow down");
  expect(node().effects).toEqual([drop, inner]);
  await app.press("label:Inner Shadow visible");
  expect(node().effects?.[1]).toEqual({ ...inner, visible: false });
  await app.press("label:Move Inner Shadow up");
  await app.press("label:Remove Inner Shadow");
  expect(node().effects).toEqual([drop]);
  await app.press("label:Undo");
  expect(node().effects?.[0]?.id).toBe(inner?.id);
  expect(Kyanbasu.testAcquire("Stack test")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Soft Light ▾", "Add Inner Shadow", "Move Inner Shadow down",
    "Inner Shadow visible", "Remove Inner Shadow"]) expect(app.enabled("label:" + label)).toBe(false);
  await app.press("label:Stop >> nth=0");
  dispatch({ type: "group_nodes", id: "g", ids: ["box"] }, { type: "set_selection", ids: ["g"] });
  await app.waitFor("label:Pass Through ▾");
  await app.press("label:Pass Through ▾");
  await app.press("label:Normal");
  expect(node("g").blend_mode).toBe("normal");
});

test("Frame grid edits preserve IDs and are disabled for viewers", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 2000 });
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "box", node: { kind: "frame" } },
    { type: "set_selection", ids: ["box"] });
  await app.waitFor("label:Add Uniform");
  for (const kind of ["Uniform", "Columns", "Rows"]) {
    await app.press("label:Add " + kind);
    const grid = node().layout_grids![0];
    expect(grid.kind).toBe(kind.toLowerCase());
    if (kind === "Uniform") await change(app, "Offset", "-2");
    else {
      await change(app, "Count", "8");
      await app.press("label:End");
    }
    await change(app, "Grid size", "12");
    await app.press("label:" + kind + " visible");
    expect(node().layout_grids).toEqual([{ ...grid, size: 12, visible: false,
      ...(kind === "Uniform" ? { offset: -2 } : { count: 8, align: "end" }) }]);
    await app.press("label:Remove " + kind);
    expect(node().layout_grids).toEqual([]);
  }
  await app.press("label:Add Uniform");
  expect(Kyanbasu.testAcquire("Grid test")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Add Uniform", "Add Columns", "Add Rows", "Uniform visible", "Remove Uniform"])
    expect(app.enabled("label:" + label)).toBe(false);
  await app.press("label:Stop >> nth=0");
});

test("Frame grid edits remain separate from viewer View toggles", async () => {
  const app = await open("./tests/MenuProbe.tsx", { platform: "macos" });
  dispatch({ type: "new_document" });
  expect(Kyanbasu.testAcquire("View test")).toBe(true);
  await app.waitFor("viewer 0");
  for (const label of ["Rulers", "Layout Grids", "Snap to Geometry", "Smart Guides", "Snap to Grids"]) {
    const path = "View > " + label;
    const item = () => app.menu()!.find((entry) => entry.label === path)!;
    await app.rightClick("id:probe");
    const before = item().checked;
    expect(item().disabled).toBe(false);
    await app.chooseMenuItem(path);
    await app.rightClick("id:probe");
    expect(item().checked).toBe(!before);
    await app.chooseMenuItem(path);
  }
  Kyanbasu.stop();
  await app.waitFor("editable 0");
});

test("Constraints Inspector edits direct children of an Instance and disables for viewers", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1320, height: 1800 });
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "main", node: { kind: "frame", width: 120, height: 120 } },
    { type: "create_node", id: "child", parent: "main", node: { kind: "rectangle", x: 10, y: 10, width: 20, height: 20 } },
    { type: "create_component", ids: ["main"] },
    { type: "create_instance", component: "main", id: "copy", x: 200, y: 0 },
  );
  const leaf = (Kyanbasu.node("copy") as unknown as { children: string[] }).children[0];
  dispatch({ type: "set_selection", ids: [leaf] });
  await app.waitFor("label:Horizontal · Start ▾");
  await app.press("label:Horizontal · Start ▾");
  await app.press("label:Horizontal End");
  expect(node(leaf).constraints).toEqual({ horizontal: "end", vertical: "start" });
  expect(Kyanbasu.testAcquire("Constraints test")).toBe(true);
  await app.waitFor("is working");
  expect(app.enabled("label:Horizontal · End ▾")).toBe(false);
  await app.press("label:Stop >> nth=0");
});

test("rich typography targets whole nodes and mixed scalar ranges", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 960 });
  await app.waitFor("Untitled");
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "box", node: { kind: "text", content: "🎨abcd" } },
    { type: "set_selection", ids: ["box"] });
  await app.waitFor("label:Strikethrough");
  await app.press("label:Strikethrough");
  await change(app, "Letter spacing", "2");
  await change(app, "Line height", "35");
  await change(app, "Text color", "aa2200");
  expect(node().strikethrough).toBe(true);
  expect(node().letter_spacing).toBe(2);
  expect(node().line_height).toBe(35);
  expect(node().fills.at(-1)).toEqual({ type: "solid", color: "#aa2200ff" });
  dispatch({ type: "format_text", id: "box", start: 1, end: 2, style: { italic: true, font_size: 28 } },
    { type: "begin_text_edit", id: "box" }, { type: "set_text_selection", anchor: 4, caret: 1 });
  await app.waitFor("label:Italic · Mixed");
  expect(app.value("label:Size")).toBe("");
  await app.press("label:Italic · Mixed");
  expect(node().spans?.[1]?.style.italic).toBe(true);
  expect(!!app.layout("id:inline-sink")).toBe(true);
  await change(app, "Size", "24");
  expect(node().spans).toEqual([{ start: 1, end: 4, style: { italic: true, font_size: 24 } }]);
  expect(node().font_size === 24).toBe(false);
  await change(app, "Text color", "0055ee");
  expect(node().spans?.[0].style.color).toBe("#0055eeff");
  expect(node().fills.at(-1)).toEqual({ type: "solid", color: "#aa2200ff" });
  dispatch({ type: "end_text_edit", commit: true });
  await app.waitUntil(() => !app.layout("id:inline-sink"));
  dispatch({ type: "begin_text_edit", id: "box" });
  await app.waitFor("id:inline-sink");
  await change(app, "Weight", "550");
  expect(node().font_weight).toBe(550);
  expect(Kyanbasu.testAcquire("Typography viewer")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Bold", "Italic", "Underline", "Strikethrough"])
    expect(app.enabled("label:" + label)).toBe(false);
  Kyanbasu.stop();
});

test("rich typography Cmd+B/I/U toggles and ignores marked text", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 960 });
  await app.waitFor("Untitled");
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "box", node: { kind: "text", content: "🎨abcd" } },
    { type: "begin_text_edit", id: "box" }, { type: "set_text_selection", anchor: 1, caret: 4 });
  await app.waitFor("id:inline-sink");
  for (const key of ["b", "i", "u"]) await app.keyboard.press("cmd+" + key);
  const expected = [{ start: 1, end: 4, style: { font_weight: 700, italic: true, underline: true } }];
  expect(node().spans).toEqual(expected);
  await app.compose("id:inline-sink", "拼");
  await app.waitUntil(() => !!app.accessibility("label:Bold")?.disabled);
  await app.keyboard.press("cmd+b");
  expect(node().spans).toEqual(expected);
  await app.compose("id:inline-sink", "");
  await app.waitUntil(() => !app.accessibility("label:Bold")?.disabled);
  await app.keyboard.press("cmd+b");
  expect(node().spans?.[0].style.font_weight).toBe(400);
  dispatch({ type: "end_text_edit", commit: true });
});

test("SVG clipboard and Inspector export presets", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 1800,
    clipboard: '  <svg width="42" height="23"><rect width="10" height="20"/></svg>' });
  app.onDialog(d => { throw new Error(JSON.stringify(d)); });
  dispatch({ type: "new_document" });
  await app.waitFor("Untitled");
  await app.keyboard.press("cmd+v");
  await app.waitFor("label:Add preset");
  expect(node("n1").kind).toBe("frame");
  const presets = () => node("n1").export_presets!;
  await app.press("label:Add preset");
  await app.waitFor("label:SVG");
  expect(presets()[0].format).toBe("png");
  await app.press("label:SVG");
  await app.waitFor("label:Outline text");
  await app.press("label:Outline text");
  await change(app, "Scale ×", "2");
  await change(app, "Suffix", "@2x");
  expect(presets()[0]).toEqual({ id: presets()[0].id, format: "svg", scale: 2, suffix: "@2x", outline_text: true });
  expect(Kyanbasu.testAcquire("Exports")).toBe(true);
  await app.waitFor("is working");
  for (const label of ["Add preset", "PNG", "SVG", "Scale ×", "Suffix", "Outline text", "Remove preset"])
    expect(app.enabled("label:" + label)).toBe(false);
  expect(app.enabled("label:Export…")).toBe(true);
  Kyanbasu.stop();
  await app.waitUntil(() => app.enabled("label:Remove preset"));
  await app.press("label:Remove preset");
  expect(presets().length).toBe(0);
});

async function chooseValue(app: App, label: string, choice: string) {
  await app.waitFor("label:" + label);
  await app.press("label:" + label);
  await app.press("label:" + choice);
}

async function viewer(app: App, labels: string[]) {
  expect(Kyanbasu.testAcquire("Design viewer " + labels[0])).toBe(true);
  await app.waitFor("is working");
  for (const label of labels) {
    await app.waitFor("label:" + label);
    expect(app.enabled("label:" + label)).toBe(false);
  }
  if (app.shows("label:Go to Main")) expect(app.enabled("label:Go to Main")).toBe(true);
  Kyanbasu.stop();
  await app.waitUntil(() => !app.shows("is working"));
}

test("M2d Variables CRUD, page and frame inheritance, unbind and undo detach", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 1200 });
  await app.waitFor("Untitled");
  app.onDialog(d => { throw new Error(JSON.stringify(d)); });
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "box", node: { kind: "frame", name: "Card" } });
  await app.press("label:Variables");
  await app.press("label:Add Collection");
  await app.waitFor("label:Collection name");
  await change(app, "Collection name", "Theme");
  await app.waitFor("label:Delete collection Theme");
  await app.press("label:Add Mode");
  await app.waitFor("label:Mode Dark");
  await change(app, "Mode Dark", "Night");
  await app.waitFor("label:Mode Night");
  await change(app, "Mode Night", "Dark");
  await app.waitFor("label:Mode Dark");
  await app.press("label:Number");
  await app.waitFor("label:number name");
  await change(app, "number name", "Alpha");
  await app.waitFor("label:Delete variable Alpha");
  await change(app, "Alpha · Dark", "0.3");
  await viewer(app, ["Add Collection", "Collection name", "Delete collection Theme", "Mode Light", "Add Mode",
    "Remove mode Dark", "Default · Light", "Color", "Number", "String", "Boolean", "number name", "Alpha · Dark",
    "Alpha · Light alias · Literal", "Delete variable Alpha"]);
  await app.press("label:Variables");
  await chooseValue(app, "Theme · Auto (inherited)", "Dark");
  await app.waitFor("label:Theme · Dark");
  await viewer(app, ["Theme · Dark"]);
  await app.press("label:Card");
  await chooseValue(app, "Opacity · Unbound", "Alpha");
  await app.waitFor("label:Opacity · Alpha");
  expect(node().opacity.toFixed(2)).toBe("0.30");
  await chooseValue(app, "Theme · Auto (inherited)", "Light");
  await app.waitFor("label:Theme · Light");
  expect(node().opacity).toBe(1);
  await chooseValue(app, "Theme · Light", "Auto (inherited)");
  await app.waitFor("label:Theme · Auto (inherited)");
  await viewer(app, ["Theme · Auto (inherited)", "Opacity · Alpha", "Radius TL · Unbound"]);
  await chooseValue(app, "Opacity · Alpha", "Unbound");
  await app.waitFor("label:Opacity · Unbound");
  expect(node().bindings?.opacity).toBe(undefined);
  await chooseValue(app, "Opacity · Unbound", "Alpha");
  await app.waitFor("label:Opacity · Alpha");
  const bound = node().bindings?.opacity;
  await app.press("label:Variables");
  await app.press("label:Delete variable Alpha");
  await app.waitUntil(() => !app.shows("label:number name"));
  expect(node().bindings?.opacity).toBe(undefined);
  expect(node().opacity.toFixed(2)).toBe("0.30");
  await app.press("label:Undo");
  await app.waitFor("label:number name");
  expect(node().bindings?.opacity).toBe(bound);
  await app.press("label:Variables");
  dispatch({ type: "set_selection", ids: [] });
  await chooseValue(app, "Theme · Dark", "Auto (inherited)");
  await app.waitFor("label:Theme · Auto (inherited)");
  await app.press("label:Variables");
  await app.press("label:Remove mode Dark");
  await app.waitUntil(() => !app.shows("label:Mode Dark"));
  await app.press("label:Delete collection Theme");
  await app.waitUntil(() => !app.shows("label:Collection name"));
  expect(app.dialogs()).toEqual([]);
});

test("M2d Combine as Variants, slots, exposed properties, variant transfer and viewer", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1400, height: 1400 });
  await app.waitFor("Untitled");
  dispatch({ type: "new_document" });
  dispatch(...["a", "b", "one", "two"].flatMap(id => [
    { type: "create_node", id, node: { kind: "frame", name: id.length === 1 ? "State=" + id : id } },
    { type: "create_component", ids: [id] },
  ]), { type: "set_selection", ids: ["a", "b"] });
  await app.waitFor("label:Combine as Variants");
  await viewer(app, ["Combine as Variants"]);
  await app.press("label:Combine as Variants");
  await app.waitFor("label:Default variant · State=a");
  await viewer(app, ["Default variant · State=a", "Axis", "State value >> nth=0", "Add State value",
    "Add Axis", "Delete Component Set", "Create Instance", "Boolean", "InstanceSwap"]);
  await app.press("label:Add Axis");
  await app.waitFor("label:Remove axis Axis 2");
  await app.press("label:Remove axis Axis 2");
  await app.waitUntil(() => !app.shows("label:Remove axis Axis 2"));
  for (const [type, name] of [["Boolean", "Show"], ["Text >> nth=1", "Title"], ["InstanceSwap", "Swap"]]) {
    await app.press("label:" + type);
    await app.waitFor("label:Define Property");
    await app.press("label:Define Property");
    await app.waitFor("label:Remove property " + name);
  }
  await viewer(app, ["Remove property Show", "Remove property Title", "Remove property Swap"]);
  dispatch({ type: "create_node", id: "caption", parent: "a", node: { kind: "text", content: "Hi" } },
    { type: "set_selection", ids: ["caption"] });
  await app.waitFor("label:Slot ID");
  await change(app, "Slot ID", "label");
  await chooseValue(app, "Content · Unexposed", "Title");
  await chooseValue(app, "Visible · Unexposed", "Show");
  await app.waitFor("label:Visible · Show");
  await viewer(app, ["Slot ID", "Content · Title", "Visible · Show"]);
  expect(node("caption").slot_id).toBe("label");
  const bindings = node("caption").prop_bindings!;
  dispatch({ type: "create_node", id: "lost", parent: "a", node: { kind: "rectangle", name: "Unique" } },
    { type: "create_node", id: "other", parent: "b", node: { kind: "text", prop_bindings: bindings } },
    { type: "create_instance", component: "a", id: "copy", x: 100, y: 10 },
    { type: "set_selection", ids: ["copy"] });
  await app.waitFor("label:State · a");
  const child = () => node(node("copy").children![0]);
  dispatch({ type: "update_node", id: child().id, patch: { opacity: 0.5 } },
    { type: "update_node", id: node("copy").children![1], patch: { opacity: 0.6 } });
  await change(app, "Title", "Updated");
  await app.waitUntil(() => child().content === "Updated");
  await app.press("label:Show");
  await app.waitUntil(() => !child().visible);
  await chooseValue(app, "Swap · one", "two >> nth=1");
  await app.waitFor("label:Swap · two");
  await viewer(app, ["State · a", "Show", "Title", "Swap · two", "Reset Properties", "Detach"]);
  await chooseValue(app, "State · a", "b");
  await app.waitFor("label:State · b");
  await app.waitFor("unmapped override lost in copy switching to b");
  expect(node("copy").component).toBe("b");
  expect(child().content).toBe("Updated");
  expect(child().visible).toBe(false);
  expect(child().opacity).toBe(0.5);
  await app.press("label:Reset Properties");
  await app.waitUntil(() => child().visible);
  expect(node("copy").prop_values).toBe(undefined);
  expect(app.dialogs()).toEqual([]);
});

test("M2d typed aliases and Inspector binding controls", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 1600 });
  await app.waitFor("Untitled");
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "box", node: { kind: "text", name: "Caption", content: "Before",
    fills: [{ type: "solid", color: "#ffffffff" }] } }, { type: "set_selection", ids: ["box"] });
  await app.press("label:Variables");
  await app.press("label:Add Collection");
  await app.waitFor("label:Add Mode");
  await app.press("label:Color");
  await app.waitFor("label:color 1 · Light");
  await change(app, "color 1 · Light", "#abcd12ff");
  await app.press("label:Color");
  await chooseValue(app, "color 2 · Light alias · Literal", "color 1");
  await app.waitFor("label:color 2 · Light alias · color 1");
  await app.press("label:String");
  await app.waitFor("label:string 3 · Light");
  await change(app, "string 3 · Light", "After");
  await app.press("label:Boolean");
  await app.waitFor("label:boolean 4 · Light · true");
  await app.press("label:boolean 4 · Light · true");
  await viewer(app, ["boolean 4 · Light · false", "string 3 · Light", "color 2 · Light alias · color 1"]);
  await app.press("label:Variables");
  await chooseValue(app, "Fill 1 · Unbound", "color 2");
  await chooseValue(app, "Text content · Unbound", "string 3");
  await chooseValue(app, "Visible · Unbound", "boolean 4");
  await app.waitFor("label:Visible · boolean 4");
  expect(node().visible).toBe(false);
  expect(node().content).toBe("After");
  expect(node().fills[0]).toEqual({ type: "solid", color: "#abcd12ff" });
  await viewer(app, ["Fill 1 · color 2", "Text content · string 3", "Visible · boolean 4"]);
  expect(app.dialogs()).toEqual([]);
});

test("M2d Insert menu requires multiple unlocked mains and human control", async () => {
  const app = await open("./tests/MenuProbe.tsx", { platform: "macos" });
  dispatch({ type: "new_document" });
  dispatch(...["a", "b"].flatMap(id => [
    { type: "create_node", id, node: { kind: "frame" } }, { type: "create_component", ids: [id] },
  ]), { type: "set_selection", ids: ["a", "b"] });
  await app.waitFor("editable 2");
  for (const busy of [false, true]) {
    if (busy) {
      expect(Kyanbasu.testAcquire("Variant menu")).toBe(true);
      await app.waitFor("viewer 2");
    }
    await app.rightClick("id:probe");
    expect(app.menu()!.find(item => item.label === "Insert > Combine as Variants")?.disabled).toBe(busy);
    await app.closeMenu();
  }
  Kyanbasu.stop();
  await app.waitFor("editable 2");
  dispatch({ type: "update_node", id: "a", patch: { locked: true } }, { type: "set_selection", ids: ["a"] });
  await app.waitFor("editable 1");
  dispatch({ type: "set_selection", ids: ["a", "b"] });
  await app.waitFor("editable 2");
  await app.rightClick("id:probe");
  expect(app.menu()!.find(item => item.label === "Insert > Combine as Variants")?.disabled).toBe(true);
  await app.closeMenu();
});

test("inline typing does not echo stale carets but explicit selections still reach AppKit", () => {
  const range = inlineRange();
  expect(range({ value: "a", start: 1, end: 1 })).toEqual({ start: 1, end: 1 });
  for (const value of ["ab", "abc", "abc"]) {
    expect(range({ value, start: value.length, end: value.length })).toBe(undefined);
  }
  expect(range({ value: "abc", start: 0, end: 3 })).toEqual({ start: 0, end: 3 });
  expect(range({ value: "x", start: 1, end: 1 })).toBe(undefined);
  expect(range({ value: "x", start: 0, end: 0 })).toEqual({ start: 0, end: 0 });
});

test("a canvas press inside inline text keeps keyboard input in the sink", async () => {
  const app = await open("./App.tsx", { platform: "macos", width: 1280, height: 900 });
  await app.waitFor("Untitled");
  dispatch({ type: "new_document" });
  dispatch(
    { type: "create_node", id: "line", node: { kind: "text", content: "abc", font_size: 32 } },
    { type: "begin_text_edit", id: "line" });
  await app.waitFor("id:inline-sink");
  await app.touch([{ id: 1, actions: [
    { type: "down", target: "id:canvas", position: { x: 2, y: 12 } }, { type: "up" },
  ] }]);
  // Headless touch does not synthesize AppKit's separate press-down.
  dispatch({ type: "input", event: { type: "pointer_down", x: 2, y: 12, clicks: 1 } },
    { type: "input", event: { type: "pointer_up", x: 2, y: 12 } });
  await app.wait(50);
  await app.keyboard.press("x");
  expect(node("line").content).toBe("xabc");
  dispatch({ type: "set_text_selection", anchor: 0, caret: 3 });
  await app.waitFor("label:Size");
  await app.type("label:Size", "24");
  await app.keyboard.press("cmd+a");
  await app.touch([{ id: 1, actions: [
    { type: "down", target: "id:canvas", position: { x: 2, y: 12 } },
  ] }]);
  dispatch({ type: "input", event: { type: "pointer_down", x: 2, y: 12, clicks: 1 } });
  await app.touch([{ id: 1, actions: [{ type: "up" }] }]);
  await app.wait(50);
  await app.keyboard.press("y");
  expect(node("line").content).toBe("yxabc");
  dispatch({ type: "set_text_selection", anchor: 0, caret: 5 });
  await app.waitFor("label:Size");
  await app.type("label:Size", "24");
  await app.keyboard.press("cmd+a");
  expect(node("line").content).toBe("yxabc");
  // Returning to the same selection must refocus even without a range change.
  await app.touch([{ id: 1, actions: [
    { type: "down", target: "id:canvas", position: { x: 2, y: 12 } }, { type: "up" },
  ] }]);
  await app.wait(50);
  await app.keyboard.press("z");
  expect(node("line").content).toBe("z");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.layout("id:inline-sink"));
});

test("inline restore survives coalesced release, respects blur and isolates Escape", () => {
  const frames: Array<(time: number) => void> = [];
  const flush = () => frames.splice(0).forEach(cb => cb(0));
  let focused = 0;
  const restore = inlineRestore(() => focused++, cb => frames.push(cb));
  restore.request();
  restore.endPress();
  restore.cleared();
  expect(focused).toBe(0);
  flush();
  expect(focused).toBe(1);

  restore.request();
  restore.endPress();
  restore.cancel(); // Inspector blur commits the edit.
  restore.cleared();
  flush();
  expect(focused).toBe(1);

  restore.request();
  restore.endPress();
  restore.request(); // Escape before the old release expires.
  flush();
  restore.cleared();
  flush();
  expect(focused).toBe(2);

  restore.request();
  restore.endPress();
  flush(); // Inside click, edit stays active.
  restore.cleared();
  flush();
  expect(focused).toBe(2);
});

test("Escape and outside presses restore canvas shortcuts after inline editing", async () => {
  // Only simulated Linux delivers raw canvas keys in nsh-testing.
  const app = await open("./App.tsx", { platform: "linux", width: 1280, height: 900 });
  await app.waitFor("Untitled");
  dispatch({ type: "new_document" });
  dispatch({ type: "create_node", id: "line", node: { kind: "text", content: "abc" } });
  for (const key of ["escape", "outside", "inspector"]) {
    dispatch({ type: "begin_text_edit", id: "line" });
    await app.waitFor("id:inline-sink");
    if (key === "inspector") {
      dispatch({ type: "set_text_selection", anchor: 0, caret: 3 });
      await app.waitFor("label:Size");
      await app.type("label:Size", "24");
      await app.keyboard.press("cmd+a");
      expect(!!app.layout("id:inline-sink")).toBe(true);
    }
    if (key === "escape") await app.keyboard.press("escape");
    else {
      await app.touch([{ id: 1, actions: [
        { type: "down", target: "id:canvas", position: { x: 220, y: 200 } },
      ] }]);
      dispatch({ type: "input", event: { type: "pointer_down", x: 220, y: 200, clicks: 1 } });
      await app.touch([{ id: 1, actions: [{ type: "up" }] }]);
    }
    await app.waitUntil(() => !app.layout("id:inline-sink"));
    await app.wait(50);
    dispatch({ type: "set_selection", ids: ["line"] });
    const x = node("line").x;
    await app.keyboard.press("right");
    expect(node("line").x).toBe(x + 1);
  }
});
