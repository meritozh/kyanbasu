import { inputFocus } from "./src/store/focus";
import { cleanup, effect, signal, keymap, mount, View, type ViewRef } from "nsh";
import { Application, Window } from "nsh/desktop";
import { Canvas, Kyanbasu } from "kyanbasu-native";
import { Toolbar } from "./src/panels/Toolbar";
import { Layers } from "./src/panels/Layers";
import { Inspector } from "./src/panels/Inspector";
import { Agent, agentVisible } from "./src/panels/Agent";
import { inlineEvents, inlineRange } from "./src/store/inline";
import { installMenu } from "./src/store/menu";
import { Input } from "nsh/base";
import { canvasMenu } from "./src/store/context_menu";
import { canEdit, inlineShortcut, inlineInput, imagePath, dropImages } from "./src/store/editor";

function InlineSink(props: { id: string; bind: (r: ViewRef | null) => void; restore: () => void }) {
  // Keep late blur callbacks bound to the node that owned this input.
  const focus = inputFocus(true);
  const id = props.id;
  const send = (event: object) => Kyanbasu.textInput(id, event);
  const events = inlineEvents(send);
  const range = inlineRange();
  cleanup(events.cancel);
  const unbind = keymap.bind("escape", () => {
    if (send({ commit: false })) props.restore();
  }, { when: "always", forFocus: true });
  cleanup(unbind);
  for (const key of ["b", "i", "u"]) {
    cleanup(keymap.bind("cmd+" + key, () => inlineShortcut(key), { when: "always", forFocus: true }));
  }
  return (
    <Input ref={props.bind} testID="inline-sink" class="pointer-events-none absolute w-4 h-5 opacity-0"
      style={{ left: inlineInput().x, top: inlineInput().y }}
      autoFocus autoCapitalize="none" autoCorrect={false} multiline value={inlineInput().value}
      selectedRange={range(inlineInput())}
      onChange={e => {
        const { value, start, end } = inlineInput();
        events.input(e.value, value, Math.min(start, end), Math.max(start, end));
      }}
      onSelectionChange={e => events.select(e.start, e.end)}
      onCompositionChange={e => events.compose(e.text)}
      onFocus={focus.focus} onBlur={() => {
        focus.blur();
        events.cancel();
        // Let an Inspector field take focus without destroying its target range.
        const { composing, anchor, caret } = inlineInput();
        if (composing || anchor === caret) send({ commit: true });
      }} />
  );
}

function App() {
  const dragging = signal(false);
  const contextMenu = canvasMenu();
  let canvas: ViewRef | null = null;
  let sink: ViewRef | null = null;
  // AppKit can focus Canvas only after the edit subscription has restored
  // focusability. A press can also reselect the exact same word or line.
  let restorePending = false;
  const restore = () => { restorePending = true; };
  effect(() => {
    if (inlineInput().id || !restorePending) return;
    restorePending = false;
    requestAnimationFrame(() => {
      if (canEdit() && !inlineInput().id) canvas?.focus();
    });
  });
  const canvasPress = () => {
    if (!inlineInput().id) return;
    sink?.focus();
    restore();
  };
  const endPress = () => { restorePending = false; };
  // nsh owns the returned Stop and releases it when this mount ends.
  void Kyanbasu.start();
  installMenu();
  return (
    <View class="flex-1 bg-background">
      <Toolbar />
      <View class="flex-1 flex-row">
        <Layers />
        <View class="flex-1" onTouchStartCapture={canvasPress}
          onTouchEndCapture={endPress} onTouchCancelCapture={endPress}>
          <Canvas ref={r => { canvas = r }} testID="canvas" class="flex-1"
            onContextMenu={e => { canvas?.focus(); contextMenu(e); }}
            onFileDragEnter={e => dragging.set(canEdit() && (e.uris.some(uri => !!imagePath(uri))
              || e.mimeTypes.some(type => /^image\/(png|jpeg|svg\+xml)$/i.test(type))))}
            onFileDragLeave={() => dragging.set(false)}
            onFileDrop={e => { dragging.set(false); void dropImages(e.uris, canvas, e.pagePosition); }} />
          <If when={canEdit() && dragging()}>
            <View class="pointer-events-none absolute inset-0 border-2 border-blue-500 opacity-60" />
          </If>
          <Each of={canEdit() && inlineInput().id ? [inlineInput().id] : []} key={id => id}>
            {id => <InlineSink id={id()} bind={r => { sink = r }} restore={restore} />}
          </Each>
        </View>
        <Inspector />
        <If when={agentVisible()}>
          <Agent />
        </If>
      </View>
    </View>
  );
}

Application.on("quit", () => Kyanbasu.agentShutdown());

mount(() => (
  <Window id="main" minSize={{ width: 1120, height: 540 }}>
    {App}
  </Window>
));
