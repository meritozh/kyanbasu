import { cleanup, keymap, mount, View, type ViewRef } from "nsh";
import { Application, Window } from "nsh/desktop";
import { Canvas, Kyanbasu } from "kyanbasu-native";
import { Toolbar } from "./src/panels/Toolbar";
import { Layers } from "./src/panels/Layers";
import { Inspector } from "./src/panels/Inspector";
import { Agent, agentVisible } from "./src/panels/Agent";
import { installMenu } from "./src/store/menu";
import { Input } from "nsh/base";
import { canEdit, inlineInput } from "./src/store/editor";

function InlineSink(props: { restore: () => void }) {
  const id = inlineInput().id;
  const send = (event: object) => Kyanbasu.textInput(id, event);
  const unbind = keymap.bind("escape", () => {
    if (send({ commit: false })) props.restore();
  }, { when: "always", forFocus: true });
  cleanup(unbind);
  return (
    <Input testID="inline-sink" class="absolute w-4 h-5 opacity-0"
      style={{ left: inlineInput().x, top: inlineInput().y }}
      autoFocus multiline value={inlineInput().value}
      selectedRange={{ start: inlineInput().start, end: inlineInput().end }}
      onChange={e => send({ value: e.value })}
      onSelectionChange={e => send({ start: e.start, end: e.end })}
      onCompositionChange={e => send({ text: e.text })}
      onBlur={() => send({ commit: true })} />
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
          <If when={canEdit() && !!inlineInput().id}>
            <InlineSink restore={() => canvas?.focus()} />
          </If>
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
