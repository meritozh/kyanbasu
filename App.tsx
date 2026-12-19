import { mount, View } from "nsh";
import { Application, Window } from "nsh/desktop";
import { Canvas, Kyanbasu } from "kyanbasu-native";
import { Toolbar } from "./src/panels/Toolbar";
import { Layers } from "./src/panels/Layers";
import { Inspector } from "./src/panels/Inspector";
import { Agent, agentVisible } from "./src/panels/Agent";
import { installMenu } from "./src/store/menu";

function App() {
  // nsh owns the returned Stop and releases it when this mount ends.
  void Kyanbasu.start();
  installMenu();
  return (
    <View class="flex-1 bg-background">
      <Toolbar />
      <View class="flex-1 flex-row">
        <Layers />
        <Canvas testID="canvas" class="flex-1" />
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
