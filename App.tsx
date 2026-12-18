import { mount, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Canvas, Kyanbasu } from "kyanbasu-native";

function App() {
  return (
    <View class="flex-1 bg-background">
      <Text class="px-4 py-2 font-semibold text-foreground">{Kyanbasu.documentName()}</Text>
      <Canvas testID="canvas" class="flex-1" />
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
