import { type ViewRef, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Input } from "nsh/base";
import { Canvas, Kyanbasu } from "kyanbasu-native";

const camera = await Kyanbasu.toolCamera();
function Probe() {
  void Kyanbasu.start();
  let canvas: ViewRef | null = null;
  const marked = signal("");
  const value = signal("");
  const focused = signal(false);
  return (
    <View class="flex-1">
      <Canvas ref={r => { canvas = r }} testID="canvas" class="flex-1" />
      <Input testID="sink" class="absolute left-4 top-4 w-24 h-8 opacity-0"
        autoFocus={true} value={value()} onChange={e => value.set(e.value)}
        onCompositionChange={e => marked.set(e.text)}
        onFocus={() => focused.set(true)} onBlur={() => { focused.set(false); canvas?.focus() }} />
      <Text>{camera().tool + "|" + focused() + "|" + marked() + "|" + value()}</Text>
    </View>
  );
}
mount(() => <Window id="main">{Probe}</Window>);
