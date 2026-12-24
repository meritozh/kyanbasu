// Headless nsh exposes menu entries through context menus only. Build the
// application menu in the mounted engine so it reads the live editor signals.
import { mount, Text, View } from "nsh";
import { Menu, Window } from "nsh/desktop";
import { Kyanbasu } from "kyanbasu-native";
import { canEdit, inlineInput, nodes, selection } from "../src/store/editor";
import { applicationMenu } from "../src/store/menu";

function Probe() {
  void Kyanbasu.start();
  return (
    <View testID="probe" class="flex-1" onContextMenu={() => void Menu.popup(applicationMenu(selection))}>
      <Text>{(canEdit() ? "editable " : "viewer ") + selection().length}</Text>
      <Text>{nodes()[0]?.fills[0]?.type ?? ""}</Text>
      <Text>{inlineInput().id ? `range ${inlineInput().start}-${inlineInput().end}` : ""}</Text>
    </View>
  );
}

mount(() => <Window id="main">{Probe}</Window>);
