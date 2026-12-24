// Headless nsh exposes menu entries through context menus only. Build the
// application menu in the mounted engine so it reads the live editor signals.
import { Clipboard, mount, signal, Text, View } from "nsh";
import { Menu, Window } from "nsh/desktop";
import { Kyanbasu } from "kyanbasu-native";
import { copyCanvas, pasteCanvas, canEdit, inlineInput, nodes, selection } from "../src/store/editor";
import { applicationMenu } from "../src/store/menu";
import { inlineEvents } from "../src/store/inline";
import { Action } from "../src/ui/Controls";

function Probe() {
  void Kyanbasu.start();
  const frames: Array<(time: number) => void> = [];
  const fileResult = signal("");
  const flushed = signal(false);
  const events = inlineEvents(event => Kyanbasu.textInput(inlineInput().id, event), cb => frames.push(cb));
  return (
    <View testID="probe" class="flex-1" onContextMenu={() => void Menu.popup(applicationMenu(selection))}>
      <Text>{(canEdit() ? "editable " : "viewer ") + selection().length}</Text>
      <Action label="Paste text only" onPress={() => void pasteCanvas({
        readText: () => Clipboard.readText(), readFiles: async () => [], readImage: async () => null,
      })} />
      <Action label="Paste PDF" onPress={() => {
        let iconRead = false;
        void pasteCanvas({
          readText: async () => "sample.pdf", readFiles: async () => ["file:///sample.pdf"],
          readImage: async () => { iconRead = true; return null; },
        }).then(() => fileResult.set(iconRead ? "icon read" : "file ignored"));
      }} />
      <Text>{fileResult()}</Text>
      <Action label="Refused cut" onPress={() => void copyCanvas(true, {
        writeText: async () => "failed", readText: async () => "",
      })} />
      <Text>{nodes()[0]?.fills[0]?.type ?? ""}</Text>
      <Text>{inlineInput().id ? `range ${inlineInput().start}-${inlineInput().end}` : ""}</Text>
      <If when={!!inlineInput().id}>
        <Action label="Queue caret" onPress={() => events.select(1, 1)} />
        <Action label="Flush caret" onPress={() => {
          frames.shift()!(0);
          flushed.set(true);
        }} />
        <Text>{flushed() ? "flushed" : ""}</Text>
      </If>
    </View>
  );
}

mount(() => <Window id="main">{Probe}</Window>);
