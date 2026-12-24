import { inputFocus } from "./src/store/focus";
import { cleanup, keymap, mount, View, type ViewRef } from "nsh";
import { Application, Window } from "nsh/desktop";
import { Canvas, Kyanbasu } from "kyanbasu-native";
import { Toolbar } from "./src/panels/Toolbar";
import { Layers } from "./src/panels/Layers";
import { Inspector } from "./src/panels/Inspector";
import { Agent, agentVisible } from "./src/panels/Agent";
import { inlineEvents } from "./src/store/inline";
import { installMenu } from "./src/store/menu";
import { Input } from "nsh/base";
import { canEdit, inlineInput } from "./src/store/editor";

function InlineSink(props: { id: string; restore: () => void }) {
  // Keep late blur callbacks bound to the node that owned this input.
  const focus = inputFocus();
  const id = props.id;
  const send = (event: object) => Kyanbasu.textInput(id, event);
  const events = inlineEvents(send);
  cleanup(events.cancel);
  const unbind = keymap.bind("escape", () => {
    if (send({ commit: false })) props.restore();
  }, { when: "always", forFocus: true });
  cleanup(unbind);
  return (
    <Input testID="inline-sink" class="absolute w-4 h-5 opacity-0"
      style={{ left: inlineInput().x, top: inlineInput().y }}
      autoFocus autoCapitalize="none" autoCorrect={false} multiline value={inlineInput().value}
      selectedRange={{ start: inlineInput().start, end: inlineInput().end }}
      onChange={e => {
        const { value, start, end } = inlineInput();
        events.input(e.value, value, Math.min(start, end), Math.max(start, end));
      }}
      onSelectionChange={e => events.select(e.start, e.end)}
      onCompositionChange={e => events.compose(e.text)}
      onFocus={focus.focus} onBlur={() => { focus.blur(); events.cancel(); send({ commit: true }); }} />
  );
}

function App() {
  let canvas: ViewRef | null = null;
  // nsh owns the returned Stop and releases it when this mount ends.
  void Kyanbasu.start();
  installMenu();
  return (
    <View class="flex-1 bg-background">
      <Toolbar />
      <View class="flex-1 flex-row">
        <Layers />
        <View class="flex-1">
          <Canvas ref={r => { canvas = r }} testID="canvas" class="flex-1" />
          <Each of={canEdit() && inlineInput().id ? [inlineInput().id] : []} key={id => id}>
            {id => <InlineSink id={id()} restore={() => canvas?.focus()} />}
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
