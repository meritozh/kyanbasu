import { mount, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Kyanbasu } from "kyanbasu-native";

function App() {
  return (
    <View class="flex-1 items-center justify-center gap-2 bg-background">
      <Text class="text-xl font-semibold text-foreground">Kyanbasu</Text>
      <Text class="text-muted-foreground">{Kyanbasu.placeholder()}</Text>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
